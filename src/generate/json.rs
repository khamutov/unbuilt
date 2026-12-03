//! A JSON reader that keeps the keys of an object in file order. The order of the tokens in a
//! source is the order of the lines in the files written from it, and the map of `serde_json`
//! sorts its keys. A key that an object holds twice is refused, because the second would
//! otherwise replace the first without a word.

use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Null,
    Bool(bool),
    /// A number written without a fraction or an exponent, that fits 64 bits.
    Int(i64),
    Float(f64),
    String(String),
    Array(Vec<Node>),
    Object(Object),
}

/// The entries of one object, in file order, each key once.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Object(Vec<(String, Node)>);

impl Object {
    pub fn get(&self, key: &str) -> Option<&Node> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, node)| node)
    }

    pub fn contains(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Node)> {
        self.0.iter().map(|(key, node)| (key.as_str(), node))
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|(key, _)| key.as_str())
    }
}

impl Node {
    pub fn parse(text: &str) -> Result<Node, serde_json::Error> {
        serde_json::from_str(text)
    }

    pub fn as_object(&self) -> Option<&Object> {
        match self {
            Node::Object(object) => Some(object),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Node::String(text) => Some(text),
            _ => None,
        }
    }

    /// The value of a number, which is not a boolean.
    pub fn as_number(&self) -> Option<f64> {
        match self {
            Node::Int(n) => Some(*n as f64),
            Node::Float(x) => Some(*x),
            _ => None,
        }
    }
}

/// How a message names a value that is not the kind it should be.
impl fmt::Display for Node {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Node::Null => f.write_str("None"),
            Node::Bool(true) => f.write_str("True"),
            Node::Bool(false) => f.write_str("False"),
            Node::Int(n) => write!(f, "{n}"),
            Node::Float(x) => write!(f, "{x:?}"),
            Node::String(text) => write!(f, "'{text}'"),
            Node::Array(_) => f.write_str("a list"),
            Node::Object(_) => f.write_str("an object"),
        }
    }
}

impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Node, D::Error> {
        deserializer.deserialize_any(NodeVisitor)
    }
}

struct NodeVisitor;

impl<'de> Visitor<'de> for NodeVisitor {
    type Value = Node;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("any JSON value")
    }

    fn visit_unit<E: de::Error>(self) -> Result<Node, E> {
        Ok(Node::Null)
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<Node, E> {
        Ok(Node::Bool(value))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Node, E> {
        Ok(Node::Int(value))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Node, E> {
        Ok(match i64::try_from(value) {
            Ok(n) => Node::Int(n),
            Err(_) => Node::Float(value as f64),
        })
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Node, E> {
        Ok(Node::Float(value))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Node, E> {
        Ok(Node::String(value.to_owned()))
    }

    fn visit_string<E: de::Error>(self, value: String) -> Result<Node, E> {
        Ok(Node::String(value))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Node, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = seq.next_element()? {
            items.push(item);
        }
        Ok(Node::Array(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Node, A::Error> {
        let mut entries: Vec<(String, Node)> = Vec::new();
        while let Some((key, node)) = map.next_entry::<String, Node>()? {
            if entries.iter().any(|(seen, _)| *seen == key) {
                return Err(de::Error::custom(format!(
                    "the key {key:?} is in one object twice"
                )));
            }
            entries.push((key, node));
        }
        Ok(Node::Object(Object(entries)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_keeps_the_order_of_its_keys() {
        let node =
            Node::parse(r#"{"b": 1, "a": {"z": null, "y": true}, "c": [1.5, "x"]}"#).unwrap();
        let object = node.as_object().unwrap();
        assert_eq!(object.keys().collect::<Vec<_>>(), ["b", "a", "c"]);
        let inner = object.get("a").unwrap().as_object().unwrap();
        assert_eq!(inner.keys().collect::<Vec<_>>(), ["z", "y"]);
    }

    #[test]
    fn a_number_with_no_fraction_is_an_int_and_one_with_a_fraction_or_exponent_is_not() {
        let node = Node::parse("[600, 600.0, 6e2, -3, 18446744073709551615]").unwrap();
        let Node::Array(items) = node else { panic!() };
        assert_eq!(items[0], Node::Int(600));
        assert_eq!(items[1], Node::Float(600.0));
        assert_eq!(items[2], Node::Float(600.0));
        assert_eq!(items[3], Node::Int(-3));
        assert!(matches!(items[4], Node::Float(_)));
    }

    #[test]
    fn a_key_twice_in_one_object_is_refused_and_the_same_key_in_two_objects_is_not() {
        let error = Node::parse(r#"{"a": 1, "a": 2}"#).unwrap_err();
        assert!(error.to_string().contains("twice"), "{error}");
        assert!(Node::parse(r#"{"a": {"k": 1}, "b": {"k": 2}}"#).is_ok());
    }
}
