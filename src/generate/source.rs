//! Reads a Design Tokens Community Group (DTCG) format 2025.10 file into tokens.
//!
//! The reader takes the subset the emitters need and refuses the rest with a message that names
//! the token, so a feature it does not read is never silently dropped.
//!
//! A source has two layers under its root, `raw` and `semantic`. A raw token holds a value. A
//! semantic token only aliases, and its dark value, if it has one, sits in
//! `$extensions.mode.dark`.
//!
//! The reader works in steps, each on what the one before made. It collects the tokens from the
//! tree, settles the type of each, parses each value with its type, resolves every alias in each
//! theme (which finds a circle and an alias of the wrong type), checks the rules of the layers, and
//! checks that no two semantic tokens write one name into the CSS.

use super::css::{custom_property, text_class};
use super::json::{Node, Object};
use super::tokens::{
    Color, Declared, Dimension, FontFamily, FontWeight, Kind, Layer, Mode, Part, Resolved,
    ShadowLayer, ShadowLayerParts, Style, StyleParts, Token, TokenId, TokenPath, Tokens, Unit,
    Value,
};
use std::collections::HashMap;
use std::fmt;

/// Why a source is refused, in plain words that name the token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenError(String);

impl TokenError {
    pub fn new(message: impl Into<String>) -> TokenError {
        TokenError(message.into())
    }
}

impl fmt::Display for TokenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for TokenError {}

fn fail<T>(message: impl Into<String>) -> Result<T, TokenError> {
    Err(TokenError::new(message))
}

/// The reserved keys of the format that this reader does not read. `$extensions` other than
/// `mode` is kept in the file and ignored.
const UNREAD: [&str; 4] = ["$ref", "$extends", "$root", "$deprecated"];
const PROPERTIES: [&str; 4] = ["$type", "$value", "$description", "$extensions"];

pub fn parse(doc: &Node) -> Result<Tokens, TokenError> {
    let Some(root) = doc.as_object() else {
        return fail("the file root: expected an object");
    };
    for key in root.keys() {
        if key.starts_with('$') {
            if key != "$description" {
                return fail(format!("the file root: {key} is not read"));
            }
        } else if Layer::from_name(key).is_none() {
            return fail(format!(
                "the file root: {key} is not a layer, the layers are {}",
                join(Layer::ALL.map(Layer::name))
            ));
        }
    }
    let mut raws = Vec::new();
    let mut groups = HashMap::new();
    for layer in Layer::ALL {
        let Some(group) = root.get(layer.name()) else {
            return fail(format!("the file has no {} layer", layer.name()));
        };
        collect(
            group,
            &TokenPath::of_layer(layer),
            None,
            &mut raws,
            &mut groups,
        )?;
    }

    let index: HashMap<TokenPath, TokenId> = raws
        .iter()
        .enumerate()
        .map(|(at, raw)| (raw.path.clone(), TokenId::new(at)))
        .collect();
    let kinds = kinds(&raws, &index)?;
    let reader = Reader { index: &index };
    let mut pending = Vec::with_capacity(raws.len());
    for (raw, kind) in raws.iter().zip(kinds) {
        let name = raw.path.to_string();
        let light = reader.declared(kind, raw.value, &raw.path, &name)?;
        let dark = match raw.dark {
            Some(node) => {
                Some(reader.declared(kind, node, &raw.path, &format!("{name} in dark"))?)
            }
            None => None,
        };
        pending.push(Pending {
            path: raw.path.clone(),
            description: raw.description.clone(),
            kind,
            light,
            dark,
        });
    }

    let mut resolver = Resolver {
        pending: &pending,
        memo: [vec![None; pending.len()], vec![None; pending.len()]],
    };
    let mut resolved = Vec::with_capacity(pending.len());
    for at in 0..pending.len() {
        let id = TokenId::new(at);
        let light = resolver.token(id, Mode::Light, &mut Vec::new())?;
        let dark = resolver.token(id, Mode::Dark, &mut Vec::new())?;
        resolved.push((light, dark));
    }
    check_layers(&pending)?;
    check_names(&pending)?;

    let tokens = pending
        .into_iter()
        .zip(resolved)
        .enumerate()
        .map(|(at, (token, resolved))| {
            Token::new(
                TokenId::new(at),
                token.path,
                token.description,
                (token.light, token.dark),
                resolved,
            )
        })
        .collect();
    Ok(Tokens::new(tokens, groups))
}

fn join<'a>(words: impl IntoIterator<Item = &'a str>) -> String {
    words.into_iter().collect::<Vec<_>>().join(", ")
}

/// A token as the tree holds it: the nodes of its values, not yet read.
struct Raw<'a> {
    path: TokenPath,
    declared: Option<Kind>,
    value: &'a Node,
    dark: Option<&'a Node>,
    description: String,
}

fn collect<'a>(
    group: &'a Node,
    path: &TokenPath,
    inherited: Option<Kind>,
    raws: &mut Vec<Raw<'a>>,
    groups: &mut HashMap<TokenPath, String>,
) -> Result<(), TokenError> {
    let at = path.to_string();
    let Some(object) = group.as_object() else {
        return fail(format!("{at}: expected an object"));
    };
    for key in object.keys() {
        if UNREAD.contains(&key) {
            return fail(format!("{at}: {key} is not read by this generator"));
        }
        if key.starts_with('$') && !PROPERTIES.contains(&key) {
            return fail(format!("{at}: {key} is not a property of the format"));
        }
    }
    let declared = match object.get("$type") {
        None => inherited,
        Some(Node::Null) => None,
        Some(node) => match node.as_str().and_then(Kind::from_name) {
            Some(kind) => Some(kind),
            None => {
                return fail(format!(
                    "{at}: $type {node} is not read, the types are {}",
                    join(Kind::ALL.map(Kind::name))
                ));
            }
        },
    };
    let description = match object.get("$description") {
        None => String::new(),
        Some(Node::String(text)) => text.clone(),
        Some(_) => return fail(format!("{at}: $description must be a string")),
    };
    let children: Vec<(&str, &Node)> = object
        .iter()
        .filter(|(key, _)| !key.starts_with('$'))
        .collect();
    for (name, _) in &children {
        if name.contains(['{', '}', '.']) {
            return fail(format!("{at}: the name '{name}' holds a brace or a dot"));
        }
    }
    if let Some(value) = object.get("$value") {
        if !children.is_empty() {
            return fail(format!(
                "{at}: a token has $value, so it cannot hold more tokens"
            ));
        }
        if path.depth() < 2 {
            return fail(format!("{at}: a layer holds tokens, it is not one"));
        }
        raws.push(Raw {
            path: path.clone(),
            declared,
            value,
            dark: dark_of(object.get("$extensions"), &at)?,
            description,
        });
        return Ok(());
    }
    if !description.is_empty() {
        groups.insert(path.clone(), description);
    }
    for (name, child) in children {
        collect(child, &path.child(name), declared, raws, groups)?;
    }
    Ok(())
}

fn dark_of<'a>(extensions: Option<&'a Node>, at: &str) -> Result<Option<&'a Node>, TokenError> {
    let modes = match extensions {
        None | Some(Node::Null) => return Ok(None),
        Some(Node::Object(extensions)) => extensions.get("mode"),
        Some(_) => return fail(format!("{at}: $extensions must be an object")),
    };
    match modes {
        None | Some(Node::Null) => Ok(None),
        Some(Node::Object(modes)) if modes.keys().all(|key| key == "dark") => {
            Ok(modes.get("dark").filter(|node| **node != Node::Null))
        }
        Some(_) => fail(format!(
            "{at}: $extensions.mode holds only dark, the light value is $value"
        )),
    }
}

/// The name an alias holds, from `{raw.color.paper.50}`.
fn alias_text(node: &Node) -> Option<&str> {
    let inner = node.as_str()?.strip_prefix('{')?.strip_suffix('}')?;
    (!inner.is_empty() && !inner.contains(['{', '}'])).then_some(inner)
}

/// Each token's type: its own, or the type of the token its alias names.
fn kinds(raws: &[Raw], index: &HashMap<TokenPath, TokenId>) -> Result<Vec<Kind>, TokenError> {
    fn of(
        at: usize,
        raws: &[Raw],
        index: &HashMap<TokenPath, TokenId>,
        memo: &mut [Option<Kind>],
        trail: &mut Vec<usize>,
    ) -> Result<Kind, TokenError> {
        let raw = &raws[at];
        if let Some(kind) = memo[at] {
            return Ok(kind);
        }
        if trail.contains(&at) {
            return fail(format!("{}: aliases go in a circle", raw.path));
        }
        if let Some(kind) = raw.declared {
            memo[at] = Some(kind);
            return Ok(kind);
        }
        let Some(text) = alias_text(raw.value) else {
            return fail(format!(
                "{}: has no $type, here or in a group above it, and is not an alias",
                raw.path
            ));
        };
        let Some(target) = TokenPath::parse(text).and_then(|path| index.get(&path)) else {
            return fail(format!(
                "{}: aliases {text}, which is not a token",
                raw.path
            ));
        };
        trail.push(at);
        let kind = of(target.at(), raws, index, memo, trail)?;
        trail.pop();
        memo[at] = Some(kind);
        Ok(kind)
    }

    let mut memo = vec![None; raws.len()];
    (0..raws.len())
        .map(|at| of(at, raws, index, &mut memo, &mut Vec::new()))
        .collect()
}

/// Reads the value of a token or a part of one, knowing which token is being read.
struct Reader<'a> {
    index: &'a HashMap<TokenPath, TokenId>,
}

impl Reader<'_> {
    fn link(&self, text: &str, owner: &TokenPath) -> Result<TokenId, TokenError> {
        match TokenPath::parse(text).and_then(|path| self.index.get(&path)) {
            Some(id) => Ok(*id),
            None => fail(format!("{owner}: aliases {text}, which is not a token")),
        }
    }

    fn declared(
        &self,
        kind: Kind,
        node: &Node,
        owner: &TokenPath,
        at: &str,
    ) -> Result<Declared, TokenError> {
        if let Some(text) = alias_text(node) {
            return self.link(text, owner).map(Declared::Alias);
        }
        Ok(match kind {
            Kind::Color => Declared::Color(color(node, at)?),
            Kind::Dimension => Declared::Dimension(dimension(node, at)?),
            Kind::FontFamily => Declared::FontFamily(font_family(node, at)?),
            Kind::FontWeight => Declared::FontWeight(font_weight(node, at)?),
            Kind::Number => Declared::Number(number(node, at)?),
            Kind::Shadow => Declared::Shadow(self.shadow(node, owner, at)?),
            Kind::Typography => Declared::Style(self.style(node, owner, at)?),
        })
    }

    fn part<T>(
        &self,
        node: &Node,
        owner: &TokenPath,
        at: &str,
        own: fn(&Node, &str) -> Result<T, TokenError>,
    ) -> Result<Part<T>, TokenError> {
        match alias_text(node) {
            Some(text) => self.link(text, owner).map(Part::Alias),
            None => own(node, at).map(Part::Own),
        }
    }

    fn shadow(
        &self,
        node: &Node,
        owner: &TokenPath,
        at: &str,
    ) -> Result<Vec<ShadowLayerParts>, TokenError> {
        let layers: Vec<&Node> = match node {
            Node::Array(items) => items.iter().collect(),
            single => vec![single],
        };
        if layers.is_empty() {
            return fail(format!("{at}: a shadow has a layer"));
        }
        let required = ["color", "offsetX", "offsetY", "blur", "spread"];
        let allowed = ["color", "offsetX", "offsetY", "blur", "spread", "inset"];
        layers
            .into_iter()
            .enumerate()
            .map(|(n, layer)| {
                let spot = format!("{at} layer {}", n + 1);
                let object = only(layer, &allowed, &required, &spot)?;
                let inset = match object.get("inset") {
                    None => false,
                    Some(Node::Bool(inset)) => *inset,
                    Some(_) => return fail(format!("{spot}: inset is true or false")),
                };
                Ok(ShadowLayerParts {
                    color: self.part(need(object, "color", &spot)?, owner, &spot, color)?,
                    offset_x: self.part(
                        need(object, "offsetX", &spot)?,
                        owner,
                        &spot,
                        dimension,
                    )?,
                    offset_y: self.part(
                        need(object, "offsetY", &spot)?,
                        owner,
                        &spot,
                        dimension,
                    )?,
                    blur: self.part(need(object, "blur", &spot)?, owner, &spot, dimension)?,
                    spread: self.part(need(object, "spread", &spot)?, owner, &spot, dimension)?,
                    inset,
                })
            })
            .collect()
    }

    fn style(&self, node: &Node, owner: &TokenPath, at: &str) -> Result<StyleParts, TokenError> {
        let keys = ["fontFamily", "fontSize", "fontWeight", "lineHeight"];
        let object = only(node, &keys, &keys, at)?;
        Ok(StyleParts {
            family: self.part(need(object, "fontFamily", at)?, owner, at, font_family)?,
            size: self.part(need(object, "fontSize", at)?, owner, at, dimension)?,
            weight: self.part(need(object, "fontWeight", at)?, owner, at, font_weight)?,
            line_height: self.part(need(object, "lineHeight", at)?, owner, at, dimension)?,
        })
    }
}

/// The object, if it holds no key outside `keys` and every key of `required`.
fn only<'a>(
    node: &'a Node,
    keys: &[&str],
    required: &[&str],
    at: &str,
) -> Result<&'a Object, TokenError> {
    let Some(object) = node.as_object() else {
        return fail(format!("{at}: expected an object"));
    };
    let mut extra: Vec<&str> = object.keys().filter(|key| !keys.contains(key)).collect();
    extra.sort_unstable();
    if !extra.is_empty() {
        return fail(format!("{at}: {} is not read here", extra.join(", ")));
    }
    let mut missing: Vec<&str> = required
        .iter()
        .copied()
        .filter(|key| !object.contains(key))
        .collect();
    missing.sort_unstable();
    if !missing.is_empty() {
        return fail(format!("{at}: needs {}", missing.join(", ")));
    }
    Ok(object)
}

fn need<'a>(object: &'a Object, key: &str, at: &str) -> Result<&'a Node, TokenError> {
    match object.get(key) {
        Some(node) => Ok(node),
        None => fail(format!("{at}: needs {key}")),
    }
}

fn unit_interval(node: &Node) -> Option<f64> {
    node.as_number().filter(|n| (0.0..=1.0).contains(n))
}

fn color(node: &Node, at: &str) -> Result<Color, TokenError> {
    let object = only(
        node,
        &["colorSpace", "components", "alpha", "hex"],
        &["colorSpace", "components", "hex"],
        at,
    )?;
    let space = need(object, "colorSpace", at)?;
    if space.as_str() != Some("srgb") {
        return fail(format!("{at}: colorSpace {space} is not read, only srgb"));
    }
    let components = need(object, "components", at)?;
    let parts = match components {
        Node::Array(items) if items.len() == 3 => items
            .iter()
            .map(unit_interval)
            .collect::<Option<Vec<f64>>>(),
        _ => None,
    };
    let Some(parts) = parts else {
        return fail(format!("{at}: components are three numbers from 0 to 1"));
    };
    let alpha = match object.get("alpha") {
        None => Some(1.0),
        Some(node) => unit_interval(node),
    };
    let Some(alpha) = alpha else {
        return fail(format!("{at}: alpha is a number from 0 to 1"));
    };
    let rgb = [0, 1, 2].map(|at| (parts[at] * 255.0).round_ties_even() as u8);
    let color = Color { rgb, alpha };
    let hex = need(object, "hex", at)?;
    let Some(hex) = hex.as_str().filter(|text| is_hex(text)) else {
        return fail(format!("{at}: hex is six lowercase hex digits after #"));
    };
    if hex != color.hex() {
        let want = (1..=5).step_by(2).map(|from| {
            let channel = u8::from_str_radix(&hex[from..from + 2], 16).unwrap_or_default();
            rounded(f64::from(channel) / 255.0)
        });
        let shown = |numbers: Vec<String>| format!("[{}]", numbers.join(", "));
        let given = match components {
            Node::Array(items) => items.iter().map(Node::to_string).collect(),
            _ => Vec::new(),
        };
        return fail(format!(
            "{at}: hex {hex} and components {} are different colors, the components of {hex} are {}",
            shown(given),
            shown(want.map(|x| format!("{x:?}")).collect())
        ));
    }
    Ok(color)
}

/// `x` to four decimals, as the components of a source are written.
fn rounded(x: f64) -> f64 {
    format!("{x:.4}").parse().unwrap_or(x)
}

fn is_hex(text: &str) -> bool {
    text.len() == 7
        && text.starts_with('#')
        && text[1..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn dimension(node: &Node, at: &str) -> Result<Dimension, TokenError> {
    let object = only(node, &["value", "unit"], &["value", "unit"], at)?;
    let value = need(object, "value", at)?.as_number();
    let unit = need(object, "unit", at)?
        .as_str()
        .and_then(|name| Unit::ALL.into_iter().find(|unit| unit.name() == name));
    match (value, unit) {
        (Some(value), Some(unit)) => Ok(Dimension { value, unit }),
        _ => fail(format!(
            "{at}: a dimension is a number and a unit, {}",
            Unit::ALL.map(Unit::name).join(" or ")
        )),
    }
}

fn font_family(node: &Node, at: &str) -> Result<FontFamily, TokenError> {
    let names: Option<Vec<String>> = match node {
        Node::String(name) => Some(vec![name.clone()]),
        Node::Array(items) => items
            .iter()
            .map(|item| item.as_str().map(str::to_owned))
            .collect(),
        _ => None,
    };
    match names.and_then(FontFamily::new) {
        Some(family) => Ok(family),
        None => fail(format!("{at}: a font family is a name or a list of names")),
    }
}

fn font_weight(node: &Node, at: &str) -> Result<FontWeight, TokenError> {
    match node {
        Node::Int(n) => FontWeight::new(*n),
        _ => None,
    }
    .ok_or_else(|| {
        TokenError::new(format!(
            "{at}: a font weight is a whole number from 1 to 1000, a name such as bold is not read"
        ))
    })
}

fn number(node: &Node, at: &str) -> Result<f64, TokenError> {
    match node.as_number() {
        Some(number) => Ok(number),
        None => fail(format!("{at}: expected a number")),
    }
}

/// A token with the values the source holds for it, and its type.
struct Pending {
    path: TokenPath,
    description: String,
    kind: Kind,
    light: Declared,
    dark: Option<Declared>,
}

impl Pending {
    fn declared(&self, mode: Mode) -> &Declared {
        match (mode, &self.dark) {
            (Mode::Dark, Some(dark)) => dark,
            _ => &self.light,
        }
    }
}

/// Replaces every alias by what it names, in a theme, and stops at the first that goes in a
/// circle or names a token of a type its place does not take.
struct Resolver<'a> {
    pending: &'a [Pending],
    memo: [Vec<Option<Resolved>>; 2],
}

impl Resolver<'_> {
    /// `trail` is the tokens being resolved above this one, so a token that names itself again
    /// is found.
    fn token(
        &mut self,
        id: TokenId,
        mode: Mode,
        trail: &mut Vec<TokenId>,
    ) -> Result<Resolved, TokenError> {
        let pending = self.pending;
        let token = &pending[id.at()];
        let slot = match mode {
            Mode::Light => 0,
            Mode::Dark => 1,
        };
        if let Some(done) = &self.memo[slot][id.at()] {
            return Ok(done.clone());
        }
        if trail.contains(&id) {
            let start = trail
                .first()
                .map_or(&token.path, |first| &pending[first.at()].path);
            return fail(format!(
                "{start}: aliases go in a circle through {}",
                token.path
            ));
        }
        trail.push(id);
        let resolved = match token.declared(mode) {
            Declared::Alias(target) => {
                let found = self.token(*target, mode, trail)?;
                if found.kind() != token.kind {
                    return Err(mismatch(token, token.kind, &pending[target.at()], &found));
                }
                found
            }
            Declared::Color(color) => Resolved::Value(Value::Color(*color)),
            Declared::Dimension(dimension) => Resolved::Value(Value::Dimension(*dimension)),
            Declared::FontFamily(family) => Resolved::Value(Value::FontFamily(family.clone())),
            Declared::FontWeight(weight) => Resolved::Value(Value::FontWeight(*weight)),
            Declared::Number(number) => Resolved::Value(Value::Number(*number)),
            Declared::Shadow(layers) => {
                let mut out = Vec::with_capacity(layers.len());
                for layer in layers {
                    out.push(ShadowLayer {
                        color: self.part(
                            &layer.color,
                            Kind::Color,
                            pull_color,
                            token,
                            mode,
                            trail,
                        )?,
                        offset_x: self.part(
                            &layer.offset_x,
                            Kind::Dimension,
                            pull_dimension,
                            token,
                            mode,
                            trail,
                        )?,
                        offset_y: self.part(
                            &layer.offset_y,
                            Kind::Dimension,
                            pull_dimension,
                            token,
                            mode,
                            trail,
                        )?,
                        blur: self.part(
                            &layer.blur,
                            Kind::Dimension,
                            pull_dimension,
                            token,
                            mode,
                            trail,
                        )?,
                        spread: self.part(
                            &layer.spread,
                            Kind::Dimension,
                            pull_dimension,
                            token,
                            mode,
                            trail,
                        )?,
                        inset: layer.inset,
                    });
                }
                Resolved::Value(Value::Shadow(out))
            }
            Declared::Style(parts) => Resolved::Style(Style {
                family: self.part(
                    &parts.family,
                    Kind::FontFamily,
                    pull_family,
                    token,
                    mode,
                    trail,
                )?,
                size: self.part(
                    &parts.size,
                    Kind::Dimension,
                    pull_dimension,
                    token,
                    mode,
                    trail,
                )?,
                weight: self.part(
                    &parts.weight,
                    Kind::FontWeight,
                    pull_weight,
                    token,
                    mode,
                    trail,
                )?,
                line_height: self.part(
                    &parts.line_height,
                    Kind::Dimension,
                    pull_dimension,
                    token,
                    mode,
                    trail,
                )?,
            }),
        };
        trail.pop();
        self.memo[slot][id.at()] = Some(resolved.clone());
        Ok(resolved)
    }

    /// One place of a composite: its own value, or what its alias comes to, which must be of the
    /// type the place needs.
    fn part<T: Clone>(
        &mut self,
        part: &Part<T>,
        wanted: Kind,
        pull: fn(&Resolved) -> Option<T>,
        owner: &Pending,
        mode: Mode,
        trail: &mut Vec<TokenId>,
    ) -> Result<T, TokenError> {
        match part {
            Part::Own(value) => Ok(value.clone()),
            Part::Alias(target) => {
                let found = self.token(*target, mode, trail)?;
                pull(&found)
                    .ok_or_else(|| mismatch(owner, wanted, &self.pending[target.at()], &found))
            }
        }
    }
}

fn mismatch(owner: &Pending, wanted: Kind, target: &Pending, found: &Resolved) -> TokenError {
    TokenError::new(format!(
        "{}: a {} aliases {}, which is a {}",
        owner.path,
        wanted.name(),
        target.path,
        found.kind().name()
    ))
}

fn pull_color(resolved: &Resolved) -> Option<Color> {
    match resolved {
        Resolved::Value(Value::Color(color)) => Some(*color),
        _ => None,
    }
}

fn pull_dimension(resolved: &Resolved) -> Option<Dimension> {
    match resolved {
        Resolved::Value(Value::Dimension(dimension)) => Some(*dimension),
        _ => None,
    }
}

fn pull_family(resolved: &Resolved) -> Option<FontFamily> {
    match resolved {
        Resolved::Value(Value::FontFamily(family)) => Some(family.clone()),
        _ => None,
    }
}

fn pull_weight(resolved: &Resolved) -> Option<FontWeight> {
    match resolved {
        Resolved::Value(Value::FontWeight(weight)) => Some(*weight),
        _ => None,
    }
}

fn check_layers(pending: &[Pending]) -> Result<(), TokenError> {
    let name_of = |id: &TokenId| pending[id.at()].path.to_string();
    for token in pending.iter().filter(|t| t.path.layer() == Layer::Raw) {
        if token.kind == Kind::Typography {
            return fail(format!(
                "{}: a text style is a semantic token, it has no place in the raw layer",
                token.path
            ));
        }
        if token.dark.is_some() {
            return fail(format!(
                "{}: a raw token has one value in every mode, put the mode on a semantic token",
                token.path
            ));
        }
        for id in token.light.aliases() {
            if pending[id.at()].path.layer() != Layer::Raw {
                return fail(format!(
                    "{}: a raw token aliases only raw tokens, not {}",
                    token.path,
                    name_of(&id)
                ));
            }
        }
    }
    for token in pending.iter().filter(|t| t.path.layer() == Layer::Semantic) {
        if token.kind == Kind::Typography && token.dark.is_some() {
            return fail(format!(
                "{}: a text style has one value in every mode, give the mode to the tokens it aliases",
                token.path
            ));
        }
        for value in [Some(&token.light), token.dark.as_ref()]
            .into_iter()
            .flatten()
        {
            if has_literal(value) {
                return fail(format!(
                    "{}: a semantic token aliases a raw token and holds no value of its own",
                    token.path
                ));
            }
        }
    }
    Ok(())
}

/// Each semantic token writes one name into the CSS: a text style its class, and any other token
/// its custom property. Two tokens that write one name would give the CSS two rules for it, and
/// the second would hide the first.
fn check_names(pending: &[Pending]) -> Result<(), TokenError> {
    let mut owners: HashMap<String, &TokenPath> = HashMap::new();
    for token in pending.iter().filter(|t| t.path.layer() == Layer::Semantic) {
        let (what, name, rule) = if token.kind == Kind::Typography {
            (
                "class",
                text_class(&token.path),
                "a text style's class is text- and the last name of its path",
            )
        } else {
            (
                "custom property",
                custom_property(&token.path),
                "a token's custom property is its path below semantic joined with dashes",
            )
        };
        if let Some(owner) = owners.get(&name) {
            return fail(format!(
                "{}: the {what} {name} is already the {what} of {owner}, and {rule}",
                token.path
            ));
        }
        owners.insert(name, &token.path);
    }
    Ok(())
}

/// Whether the value is more than aliases: a value of its own, or a composite with a part of its
/// own. A shadow always counts, because its layers are values.
fn has_literal(value: &Declared) -> bool {
    match value {
        Declared::Alias(_) => false,
        Declared::Style(parts) => {
            matches!(parts.family, Part::Own(_))
                || matches!(parts.size, Part::Own(_))
                || matches!(parts.weight, Part::Own(_))
                || matches!(parts.line_height, Part::Own(_))
        }
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::testing::{SMALL, edit, refusal, tokens};
    use std::collections::BTreeSet;
    use std::path::Path;

    fn path(text: &str) -> TokenPath {
        TokenPath::parse(text).unwrap()
    }

    fn token<'a>(tokens: &'a Tokens, text: &str) -> &'a Token {
        tokens.find(&path(text)).unwrap()
    }

    fn color_of(token: &Token, mode: Mode) -> Color {
        match token.plain(mode) {
            Some(Value::Color(color)) => *color,
            other => panic!(
                "{} is not a color in {}: {other:?}",
                token.name(),
                mode.name()
            ),
        }
    }

    /// The small source with a token or two put before `paper` in `raw.color`.
    fn with_colors(more: &str) -> String {
        edit(
            SMALL,
            "\"paper\": {",
            &format!("{more}\n      \"paper\": {{"),
        )
    }

    #[test]
    fn an_alias_resolves_in_each_mode() {
        let tokens = tokens(SMALL);
        let page = token(&tokens, "semantic.bg.page");
        assert_eq!(color_of(page, Mode::Light).rgb, [246, 245, 242]);
        assert_eq!(color_of(page, Mode::Dark).rgb, [17, 19, 21]);
        assert!(page.is_themed());
    }

    #[test]
    fn a_token_with_no_dark_value_is_the_same_in_both_modes() {
        let tokens = tokens(SMALL);
        let height = token(&tokens, "semantic.top-bar.height");
        let fifty_six = Value::Dimension(Dimension {
            value: 56.0,
            unit: Unit::Px,
        });
        assert_eq!(height.plain(Mode::Dark), Some(&fifty_six));
        assert_eq!(height.plain(Mode::Light), Some(&fifty_six));
        assert!(!height.is_themed());
    }

    #[test]
    fn a_token_that_names_a_themed_token_follows_its_theme() {
        let text = edit(
            SMALL,
            "\"page\": {",
            "\"twin\": {\"$value\": \"{semantic.bg.page}\"},\n      \"page\": {",
        );
        let tokens = tokens(&text);
        let twin = token(&tokens, "semantic.bg.twin");
        assert!(twin.is_themed());
        assert_eq!(color_of(twin, Mode::Light).rgb, [246, 245, 242]);
        assert_eq!(color_of(twin, Mode::Dark).rgb, [17, 19, 21]);
    }

    #[test]
    fn a_text_style_follows_the_dark_value_of_a_token_it_names() {
        let text = edit(
            SMALL,
            "\"sans\": {\"$value\": \"{raw.font.family.sans}\"}",
            "\"sans\": {\"$value\": \"{raw.font.family.sans}\", \"$extensions\": {\"mode\": {\"dark\": \"{raw.font.family.mono}\"}}}",
        );
        let text = edit(
            &text,
            "\"sans\": {\"$value\": [\"IBM Plex Sans\", \"system-ui\", \"sans-serif\"]}",
            "\"sans\": {\"$value\": [\"IBM Plex Sans\", \"system-ui\", \"sans-serif\"]},\n        \"mono\": {\"$value\": [\"IBM Plex Mono\", \"monospace\"]}",
        );
        let tokens = tokens(&text);
        let style = token(&tokens, "semantic.text-style.title-l");
        let family = |mode| match style.value(mode) {
            Resolved::Style(style) => style.family.names().to_vec(),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            family(Mode::Light),
            ["IBM Plex Sans", "system-ui", "sans-serif"]
        );
        assert_eq!(family(Mode::Dark), ["IBM Plex Mono", "monospace"]);
    }

    #[test]
    fn a_text_style_resolves_every_part() {
        let tokens = tokens(SMALL);
        let style = token(&tokens, "semantic.text-style.title-l");
        let (parts, resolved) = style.text_style().unwrap();
        assert_eq!(
            resolved.family.names(),
            ["IBM Plex Sans", "system-ui", "sans-serif"]
        );
        assert_eq!(resolved.size.value, 24.0);
        assert_eq!(resolved.weight.get(), 600);
        assert_eq!(resolved.line_height.value, 32.0);
        let family = parts.family.alias().map(|id| tokens.token(id).name());
        assert_eq!(family.as_deref(), Some("semantic.font.sans"));
    }

    #[test]
    fn references_reach_through_a_raw_token_that_aliases() {
        let tokens = tokens(SMALL);
        let menu = token(&tokens, "semantic.shadow.menu");
        let reached: BTreeSet<String> = tokens
            .references(menu, Mode::Light)
            .into_iter()
            .map(|id| tokens.token(id).name())
            .collect();
        let wanted = ["raw.shadow.menu", "raw.color.alpha.slate-900.12"];
        assert_eq!(reached, wanted.map(str::to_owned).into_iter().collect());
    }

    #[test]
    fn an_alpha_color_keeps_its_alpha() {
        let tokens = tokens(SMALL);
        let faint = token(&tokens, "raw.color.alpha.slate-900.12");
        assert_eq!(color_of(faint, Mode::Light).alpha, 0.12);
    }

    #[test]
    fn the_type_of_an_alias_is_its_targets() {
        let text = edit(SMALL, "\"$type\": \"color\",\n      \"page\"", "\"page\"");
        let tokens = tokens(&text);
        assert_eq!(token(&tokens, "semantic.bg.page").kind(), Kind::Color);
    }

    #[test]
    fn tokens_keep_the_order_of_the_source_not_the_order_of_their_names() {
        let tokens = tokens(SMALL);
        let raw: Vec<String> = tokens.layer(Layer::Raw).map(Token::name).collect();
        assert_eq!(
            &raw[..4],
            [
                "raw.color.paper.50",
                "raw.color.slate.900",
                "raw.color.alpha.slate-900.12",
                "raw.shadow.menu"
            ]
        );
        assert!(
            raw.iter().position(|n| n == "raw.size.56")
                > raw.iter().position(|n| n == "raw.font.size.24")
        );
    }

    #[test]
    fn a_component_on_a_half_rounds_to_the_even_channel() {
        // 0.3 * 255 is 76.5 in floating point. Channel 76 is #4c, and an even rounding gives it.
        let half = |hex: &str| {
            with_colors(&format!(
                "\"half\": {{\"$value\": {{\"colorSpace\": \"srgb\", \"components\": [0.3, 0.3, 0.3], \"hex\": \"{hex}\"}}}},"
            ))
        };
        let tokens = tokens(&half("#4c4c4c"));
        assert_eq!(
            color_of(token(&tokens, "raw.color.half"), Mode::Light).rgb,
            [76, 76, 76]
        );
        assert!(refusal(&half("#4d4d4d")).contains("are different colors"));
    }

    fn assert_refused(cases: &[(&str, String, &str)]) {
        for (name, text, wanted) in cases {
            let message = refusal(text);
            assert!(
                message.contains(wanted),
                "{name}: {message:?} lacks {wanted:?}"
            );
        }
    }

    #[test]
    fn an_alias_that_cannot_be_followed_is_refused_by_name() {
        let circle = |a: &str, b: &str| {
            with_colors(&format!(
                "\"x\": {{\"$value\": \"{a}\"}}, \"y\": {{\"$value\": \"{b}\"}},"
            ))
        };
        assert_refused(&[
            (
                "to nothing",
                edit(SMALL, "\"{raw.color.paper.50}\"", "\"{raw.color.nope}\""),
                "semantic.bg.page: aliases raw.color.nope, which is not a token",
            ),
            (
                "to nothing, in a composite",
                edit(
                    SMALL,
                    "{\"color\": \"{raw.color.alpha.slate-900.12}\", \"offsetX\": {\"value\": 0, \"unit\": \"px\"}, \"offsetY\": {\"value\": 8",
                    "{\"color\": \"{raw.color.nope}\", \"offsetX\": {\"value\": 0, \"unit\": \"px\"}, \"offsetY\": {\"value\": 8",
                ),
                "which is not a token",
            ),
            (
                "to a name that is a group",
                edit(SMALL, "\"{raw.color.paper.50}\"", "\"{raw.color.paper}\""),
                "aliases raw.color.paper, which is not a token",
            ),
            (
                "to a name in no layer",
                edit(SMALL, "\"{raw.color.paper.50}\"", "\"{other.color}\""),
                "aliases other.color, which is not a token",
            ),
            (
                "in a circle of two",
                circle("{raw.color.y}", "{raw.color.x}"),
                "aliases go in a circle",
            ),
            (
                "in a circle of itself",
                with_colors("\"x\": {\"$value\": \"{raw.color.x}\"},"),
                "aliases go in a circle",
            ),
            (
                "in a circle among tokens that have no type",
                edit(
                    SMALL,
                    "\"size\": {\n      \"$type\": \"dimension\",\n      \"56\"",
                    "\"loop\": {\"a\": {\"$value\": \"{raw.loop.b}\"}, \"b\": {\"$value\": \"{raw.loop.a}\"}},\n    \"size\": {\n      \"$type\": \"dimension\",\n      \"56\"",
                ),
                "aliases go in a circle",
            ),
            (
                "in a circle that only the dark theme has",
                edit(
                    SMALL,
                    "\"shadow\": {\n      \"$type\": \"shadow\",\n      \"menu\": {\"$value\": \"{raw.shadow.menu}\"}",
                    "\"loop\": {\"$type\": \"color\", \"a\": {\"$value\": \"{raw.color.paper.50}\", \"$extensions\": {\"mode\": {\"dark\": \"{semantic.loop.b}\"}}}, \"b\": {\"$value\": \"{raw.color.paper.50}\", \"$extensions\": {\"mode\": {\"dark\": \"{semantic.loop.a}\"}}}},\n    \"shadow\": {\n      \"$type\": \"shadow\",\n      \"menu\": {\"$value\": \"{raw.shadow.menu}\"}",
                ),
                "aliases go in a circle through",
            ),
            (
                "of another type",
                edit(SMALL, "\"{raw.color.paper.50}\"", "\"{raw.size.56}\""),
                "semantic.bg.page: a color aliases raw.size.56, which is a dimension",
            ),
            (
                "of another type in the dark theme",
                edit(SMALL, "\"{raw.color.slate.900}\"", "\"{raw.size.56}\""),
                "a color aliases raw.size.56, which is a dimension",
            ),
            (
                "of another type as a part of a composite",
                edit(
                    SMALL,
                    "\"fontSize\": \"{raw.font.size.24}\"",
                    "\"fontSize\": \"{raw.font.weight.semibold}\"",
                ),
                "a dimension aliases raw.font.weight.semibold, which is a fontWeight",
            ),
            (
                "of a text style as a part of a composite",
                edit(
                    SMALL,
                    "\"title-l\": {",
                    "\"other\": {\"$value\": {\"fontFamily\": \"{semantic.font.sans}\", \"fontSize\": \"{semantic.text-style.title-l}\", \"fontWeight\": \"{raw.font.weight.semibold}\", \"lineHeight\": \"{raw.font.line-height.32}\"}},\n      \"title-l\": {",
                ),
                "semantic.text-style.other: a dimension aliases semantic.text-style.title-l, which is a typography",
            ),
        ]);
    }

    #[test]
    fn a_value_that_is_not_what_its_type_says_is_refused_by_name() {
        let paper = |from: &str, to: &str| edit(SMALL, from, to);
        let weight = |to: &str| {
            edit(
                SMALL,
                "\"semibold\": {\"$value\": 600}",
                &format!("\"semibold\": {{\"$value\": {to}}}"),
            )
        };
        let size = |to: &str| {
            edit(
                SMALL,
                "\"56\": {\"$value\": {\"value\": 56, \"unit\": \"px\"}}",
                &format!("\"56\": {{\"$value\": {to}}}"),
            )
        };
        assert_refused(&[
            (
                "a hex that is not the components",
                paper("\"hex\": \"#f6f5f2\"", "\"hex\": \"#000000\""),
                "raw.color.paper.50: hex #000000 and components [0.9647, 0.9608, 0.949] are different colors, the components of #000000 are [0.0, 0.0, 0.0]",
            ),
            (
                "a hex in capitals",
                paper("\"hex\": \"#f6f5f2\"", "\"hex\": \"#F6F5F2\""),
                "hex is six lowercase hex digits",
            ),
            (
                "a color space it does not read",
                paper(
                    "\"colorSpace\": \"srgb\", \"components\": [0.9647",
                    "\"colorSpace\": \"display-p3\", \"components\": [0.9647",
                ),
                "colorSpace 'display-p3' is not read, only srgb",
            ),
            (
                "components out of range",
                paper("[0.9647, 0.9608, 0.949]", "[2, 0, 0]"),
                "components are three numbers from 0 to 1",
            ),
            (
                "two components",
                paper("[0.9647, 0.9608, 0.949]", "[1, 0]"),
                "components are three numbers from 0 to 1",
            ),
            (
                "an alpha out of range",
                paper("\"alpha\": 0.12", "\"alpha\": 1.5"),
                "alpha is a number from 0 to 1",
            ),
            (
                "a key of a color that is not read",
                paper("\"hex\": \"#f6f5f2\"", "\"hex\": \"#f6f5f2\", \"nope\": 1"),
                "nope is not read here",
            ),
            (
                "a color with no hex",
                paper(", \"hex\": \"#f6f5f2\"", ""),
                "raw.color.paper.50: needs hex",
            ),
            (
                "a dimension in a unit it does not read",
                size("{\"value\": 56, \"unit\": \"em\"}"),
                "a dimension is a number and a unit, px or rem",
            ),
            (
                "a dimension that is a bare number",
                size("56"),
                "raw.size.56: expected an object",
            ),
            (
                "a dimension whose number is text",
                size("{\"value\": \"56\", \"unit\": \"px\"}"),
                "a dimension is a number and a unit",
            ),
            (
                "a font weight by name",
                weight("\"bold\""),
                "a name such as bold is not read",
            ),
            (
                "a font weight of nothing",
                weight("0"),
                "a whole number from 1 to 1000",
            ),
            (
                "a font weight past 1000",
                weight("1001"),
                "a whole number from 1 to 1000",
            ),
            (
                "a font weight with a fraction",
                weight("600.0"),
                "a whole number from 1 to 1000",
            ),
            (
                "a font weight that is a boolean",
                weight("true"),
                "a whole number from 1 to 1000",
            ),
            (
                "a font family with an empty name",
                edit(
                    SMALL,
                    "[\"IBM Plex Sans\", \"system-ui\", \"sans-serif\"]",
                    "[\"IBM Plex Sans\", \"\"]",
                ),
                "a font family is a name or a list of names",
            ),
            (
                "a font family that is empty",
                edit(
                    SMALL,
                    "[\"IBM Plex Sans\", \"system-ui\", \"sans-serif\"]",
                    "[]",
                ),
                "a font family is a name or a list of names",
            ),
        ]);
    }

    /// The small source with its first shadow layer edited.
    fn first_layer(to: &str) -> String {
        edit(
            SMALL,
            "{\"color\": \"{raw.color.alpha.slate-900.12}\", \"offsetX\": {\"value\": 0, \"unit\": \"px\"}, \"offsetY\": {\"value\": 8, \"unit\": \"px\"}, \"blur\": {\"value\": 24, \"unit\": \"px\"}, \"spread\": {\"value\": 0, \"unit\": \"px\"}}",
            to,
        )
    }

    #[test]
    fn a_composite_that_is_malformed_is_refused_by_name() {
        let layer = |without: &str| {
            let whole = "{\"color\": \"{raw.color.alpha.slate-900.12}\", \"offsetX\": {\"value\": 0, \"unit\": \"px\"}, \"offsetY\": {\"value\": 8, \"unit\": \"px\"}, \"blur\": {\"value\": 24, \"unit\": \"px\"}, \"spread\": {\"value\": 0, \"unit\": \"px\"}}";
            first_layer(&whole.replacen(without, "", 1))
        };
        assert_refused(&[
            (
                "a shadow layer with no blur",
                layer(", \"blur\": {\"value\": 24, \"unit\": \"px\"}"),
                "raw.shadow.menu layer 1: needs blur",
            ),
            (
                "a shadow layer with a key it does not read",
                first_layer(
                    "{\"color\": \"{raw.color.alpha.slate-900.12}\", \"offsetX\": {\"value\": 0, \"unit\": \"px\"}, \"offsetY\": {\"value\": 8, \"unit\": \"px\"}, \"blur\": {\"value\": 24, \"unit\": \"px\"}, \"spread\": {\"value\": 0, \"unit\": \"px\"}, \"extra\": 1}",
                ),
                "raw.shadow.menu layer 1: extra is not read here",
            ),
            (
                "a shadow inset that is not a boolean",
                first_layer(
                    "{\"color\": \"{raw.color.alpha.slate-900.12}\", \"offsetX\": {\"value\": 0, \"unit\": \"px\"}, \"offsetY\": {\"value\": 8, \"unit\": \"px\"}, \"blur\": {\"value\": 24, \"unit\": \"px\"}, \"spread\": {\"value\": 0, \"unit\": \"px\"}, \"inset\": \"yes\"}",
                ),
                "inset is true or false",
            ),
            (
                "a shadow of no layers",
                edit(
                    SMALL,
                    "\"menu\": {\n        \"$value\": [",
                    "\"empty\": {\"$value\": []},\n      \"menu\": {\n        \"$value\": [",
                ),
                "raw.shadow.empty: a shadow has a layer",
            ),
            (
                "a text style with no line height",
                edit(
                    SMALL,
                    ",\n          \"lineHeight\": \"{raw.font.line-height.32}\"",
                    "",
                ),
                "semantic.text-style.title-l: needs lineHeight",
            ),
            (
                "a text style with a key it does not read",
                edit(
                    SMALL,
                    "\"fontWeight\": ",
                    "\"letterSpacing\": 1, \"fontWeight\": ",
                ),
                "letterSpacing is not read here",
            ),
        ]);
    }

    #[test]
    fn the_structure_of_the_file_is_refused_by_name() {
        // `at` is where a test puts a line: before the token `56` of `raw.size`, in the group that
        // holds it, or in the token itself.
        let before_56 = |line: &str| {
            edit(
                SMALL,
                "\"56\": {\"$value\"",
                &format!("{line}\n      \"56\": {{\"$value\""),
            )
        };
        let in_group = |line: &str| {
            edit(
                SMALL,
                "\"$type\": \"dimension\",\n      \"56\"",
                &format!("\"$type\": \"dimension\",\n      {line}\n      \"56\""),
            )
        };
        let in_token = |line: &str| {
            edit(
                SMALL,
                "\"56\": {\"$value\": {\"value\": 56, \"unit\": \"px\"}}",
                &format!("\"56\": {{\"$value\": {{\"value\": 56, \"unit\": \"px\"}}, {line}}}"),
            )
        };
        let mut cases = vec![
            (
                "a root key that is no layer",
                edit(SMALL, "{\n  \"raw\"", "{\n  \"layers\": {},\n  \"raw\""),
                "layers is not a layer, the layers are raw, semantic",
            ),
            (
                "a root key of the format",
                edit(SMALL, "{\n  \"raw\"", "{\n  \"$ref\": 1,\n  \"raw\""),
                "the file root: $ref is not read",
            ),
            (
                "a layer that is missing",
                edit(SMALL, "\"semantic\": {", "\"$description\": {"),
                "the file has no semantic layer",
            ),
            (
                "a token that holds tokens",
                in_token("\"inner\": {\"$value\": 1}"),
                "raw.size.56: a token has $value, so it cannot hold more tokens",
            ),
            (
                "a token with no type",
                edit(SMALL, "\"$type\": \"dimension\",\n      \"56\"", "\"56\""),
                "raw.size.56: has no $type, here or in a group above it, and is not an alias",
            ),
            (
                "a type it does not read",
                edit(
                    SMALL,
                    "\"$type\": \"dimension\",\n      \"56\"",
                    "\"$type\": \"gradient\",\n      \"56\"",
                ),
                "raw.size: $type 'gradient' is not read, the types are color, dimension, fontFamily, fontWeight, number, shadow, typography",
            ),
            (
                "a property that is not in the format",
                in_group("\"$nope\": 1,"),
                "raw.size: $nope is not a property of the format",
            ),
            (
                "a description that is not text",
                in_group("\"$description\": 5,"),
                "raw.size: $description must be a string",
            ),
            (
                "a name with a dot",
                before_56("\"1.5\": {\"$value\": {\"value\": 1.5, \"unit\": \"px\"}},"),
                "the name '1.5' holds a brace or a dot",
            ),
            (
                "a name with a brace",
                before_56("\"a{b\": {\"$value\": {\"value\": 1.5, \"unit\": \"px\"}},"),
                "the name 'a{b' holds a brace or a dot",
            ),
            (
                "extensions that are not an object",
                edit(
                    SMALL,
                    "\"$extensions\": {\"mode\": {\"dark\": \"{raw.color.slate.900}\"}}",
                    "\"$extensions\": 5",
                ),
                "semantic.bg.page: $extensions must be an object",
            ),
            (
                "a mode other than dark",
                edit(
                    SMALL,
                    "{\"mode\": {\"dark\": \"{raw.color.slate.900}\"}}",
                    "{\"mode\": {\"dark\": \"{raw.color.slate.900}\", \"light\": \"{raw.color.paper.50}\"}}",
                ),
                "semantic.bg.page: $extensions.mode holds only dark, the light value is $value",
            ),
            (
                "a number that is text",
                before_56("\"n\": {\"$type\": \"number\", \"$value\": \"1\"},"),
                "raw.size.n: expected a number",
            ),
        ];
        for key in ["$ref", "$extends", "$root", "$deprecated"] {
            cases.push((
                "a property of the format that the reader does not read",
                in_token(&format!("\"{key}\": true")),
                "raw.size.56: ",
            ));
        }
        assert_refused(&cases);
        for (name, text, _) in &cases[cases.len() - 4..] {
            assert!(
                refusal(text).ends_with("is not read by this generator"),
                "{name}"
            );
        }
    }

    #[test]
    fn the_rules_of_the_layers_are_refused_by_name() {
        let text_style = edit(
            SMALL,
            "\"title-l\": {\n        \"$value\"",
            "\"title-l\": {\n        \"$extensions\": {\"mode\": {\"dark\": {\"fontFamily\": \"{semantic.font.sans}\", \"fontSize\": \"{raw.font.size.24}\", \"fontWeight\": \"{raw.font.weight.semibold}\", \"lineHeight\": \"{raw.font.line-height.32}\"}}},\n        \"$value\"",
        );
        assert_refused(&[
            (
                "a semantic token with a value of its own",
                edit(
                    SMALL,
                    "\"page\": {\n        \"$value\": \"{raw.color.paper.50}\"",
                    "\"page\": {\n        \"$value\": {\"colorSpace\": \"srgb\", \"components\": [1, 1, 1], \"hex\": \"#ffffff\"}",
                ),
                "semantic.bg.page: a semantic token aliases a raw token and holds no value of its own",
            ),
            (
                "a semantic token with a dark value of its own",
                edit(
                    SMALL,
                    "\"dark\": \"{raw.color.slate.900}\"",
                    "\"dark\": {\"colorSpace\": \"srgb\", \"components\": [1, 1, 1], \"hex\": \"#ffffff\"}",
                ),
                "semantic.bg.page: a semantic token aliases a raw token and holds no value of its own",
            ),
            (
                "a semantic shadow of its own, though every part aliases",
                edit(
                    SMALL,
                    "\"menu\": {\"$value\": \"{raw.shadow.menu}\"}",
                    "\"menu\": {\"$value\": [{\"color\": \"{raw.color.paper.50}\", \"offsetX\": \"{raw.size.56}\", \"offsetY\": \"{raw.size.56}\", \"blur\": \"{raw.size.56}\", \"spread\": \"{raw.size.56}\"}]}",
                ),
                "semantic.shadow.menu: a semantic token aliases a raw token and holds no value of its own",
            ),
            (
                "a semantic text style with a part of its own",
                edit(
                    SMALL,
                    "\"fontSize\": \"{raw.font.size.24}\"",
                    "\"fontSize\": {\"value\": 24, \"unit\": \"px\"}",
                ),
                "semantic.text-style.title-l: a semantic token aliases a raw token and holds no value of its own",
            ),
            (
                "a raw token with a mode",
                edit(
                    SMALL,
                    "\"56\": {\"$value\": {\"value\": 56, \"unit\": \"px\"}}",
                    "\"56\": {\"$value\": {\"value\": 56, \"unit\": \"px\"}, \"$extensions\": {\"mode\": {\"dark\": {\"value\": 1, \"unit\": \"px\"}}}}",
                ),
                "raw.size.56: a raw token has one value in every mode, put the mode on a semantic token",
            ),
            (
                "a raw token that aliases a semantic one",
                edit(
                    SMALL,
                    "\"56\": {\"$value\"",
                    "\"x\": {\"$value\": \"{semantic.top-bar.height}\"},\n      \"56\": {\"$value\"",
                ),
                "raw.size.x: a raw token aliases only raw tokens, not semantic.top-bar.height",
            ),
            (
                "a text style with a mode",
                text_style,
                "semantic.text-style.title-l: a text style has one value in every mode, give the mode to the tokens it aliases",
            ),
            (
                "a text style in the raw layer",
                edit(
                    SMALL,
                    "\"size\": {\n      \"$type\": \"dimension\",\n      \"56\"",
                    "\"style\": {\"$type\": \"typography\", \"x\": {\"$value\": {\"fontFamily\": \"{raw.font.family.sans}\", \"fontSize\": \"{raw.font.size.24}\", \"fontWeight\": \"{raw.font.weight.semibold}\", \"lineHeight\": \"{raw.font.line-height.32}\"}}},\n    \"size\": {\n      \"$type\": \"dimension\",\n      \"56\"",
                ),
                "raw.style.x: a text style is a semantic token",
            ),
        ]);
    }

    #[test]
    fn two_semantic_tokens_that_write_one_name_into_the_css_are_refused_by_both_names() {
        let card = edit(
            SMALL,
            "\"text-style\": {\n      \"$type\": \"typography\",",
            "\"text-style\": {\n      \"$type\": \"typography\",\n      \"card\": {\"title-l\": {\"$value\": {\"fontFamily\": \"{semantic.font.sans}\", \"fontSize\": \"{raw.font.size.24}\", \"fontWeight\": \"{raw.font.weight.semibold}\", \"lineHeight\": \"{raw.font.line-height.32}\"}}},",
        );
        assert_eq!(
            refusal(&card),
            "semantic.text-style.title-l: the class .text-title-l is already the class of \
             semantic.text-style.card.title-l, and a text style's class is text- and the last name \
             of its path"
        );
        let property = edit(
            SMALL,
            "\"shadow\": {\n      \"$type\": \"shadow\",\n      \"menu\": {\"$value\": \"{raw.shadow.menu}\"}",
            "\"bg-page\": {\"$type\": \"color\", \"$value\": \"{raw.color.slate.900}\"},\n    \"shadow\": {\n      \"$type\": \"shadow\",\n      \"menu\": {\"$value\": \"{raw.shadow.menu}\"}",
        );
        assert_eq!(
            refusal(&property),
            "semantic.bg-page: the custom property --bg-page is already the custom property of \
             semantic.bg.page, and a token's custom property is its path below semantic joined \
             with dashes"
        );
    }

    #[test]
    fn a_class_and_a_custom_property_of_the_same_words_are_two_names() {
        let text = edit(
            SMALL,
            "\"text-style\": {\n      \"$type\": \"typography\",",
            "\"text\": {\"$type\": \"color\", \"title-l\": {\"$value\": \"{raw.color.paper.50}\"}},\n    \"text-style\": {\n      \"$type\": \"typography\",",
        );
        let tokens = tokens(&text);
        assert_eq!(
            custom_property(&token(&tokens, "semantic.text.title-l").path),
            "--text-title-l"
        );
        assert_eq!(
            text_class(&token(&tokens, "semantic.text-style.title-l").path),
            ".text-title-l"
        );
    }

    #[test]
    fn a_file_that_is_not_an_object_of_layers_is_refused() {
        for text in ["[]", "5", "null", "\"raw\""] {
            let doc = Node::parse(text).unwrap();
            let error = parse(&doc).unwrap_err().to_string();
            assert_eq!(error, "the file root: expected an object", "{text}");
        }
    }

    const EXAMPLE: &str = "examples/almanac/almanac.tokens.json";

    fn example() -> Tokens {
        let text =
            std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(EXAMPLE)).unwrap();
        tokens(&text)
    }

    #[test]
    fn in_the_example_source_every_semantic_token_reaches_a_raw_token_in_each_mode() {
        let tokens = example();
        for token in tokens.layer(Layer::Semantic) {
            for mode in Mode::ALL {
                let reached = tokens.references(token, mode);
                assert!(!reached.is_empty(), "{} in {}", token.name(), mode.name());
                assert!(
                    reached
                        .iter()
                        .any(|id| tokens.token(*id).path.layer() == Layer::Raw),
                    "{} in {}",
                    token.name(),
                    mode.name()
                );
            }
        }
    }

    fn luminance(color: &Color) -> f64 {
        let channel = |v: u8| {
            let s = f64::from(v) / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        let [r, g, b] = color.rgb.map(channel);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    #[test]
    fn in_the_example_source_a_higher_step_of_a_color_family_is_darker() {
        let tokens = example();
        let mut families: Vec<(String, Vec<(u32, f64)>)> = Vec::new();
        for token in tokens.layer(Layer::Raw) {
            let path = &token.path;
            if token.kind() != Kind::Color || path.depth() != 4 || path.nth(2) == Some("alpha") {
                continue;
            }
            let family = path.prefix(3).to_string();
            let step: u32 = path.last().parse().unwrap();
            let lum = luminance(&color_of(token, Mode::Light));
            match families.iter_mut().find(|(name, _)| *name == family) {
                Some((_, steps)) => steps.push((step, lum)),
                None => families.push((family, vec![(step, lum)])),
            }
        }
        assert!(!families.is_empty());
        for (family, mut steps) in families {
            steps.sort_by_key(|(step, _)| *step);
            assert!(
                steps.windows(2).all(|pair| pair[0].1 > pair[1].1),
                "{family}: {steps:?}"
            );
        }
    }

    #[test]
    fn in_the_example_source_an_alpha_color_is_its_base_color_at_an_opacity() {
        let tokens = example();
        let mut seen = 0;
        for token in tokens.layer(Layer::Raw) {
            let path = &token.path;
            if token.kind() != Kind::Color || path.depth() != 5 || path.nth(2) != Some("alpha") {
                continue;
            }
            let name = path.nth(3).unwrap();
            let base = match name.rsplit_once('-') {
                _ if name == "black" => [0, 0, 0],
                Some((family, step)) => {
                    let base = token_of(&tokens, &format!("raw.color.{family}.{step}"));
                    color_of(base, Mode::Light).rgb
                }
                None => panic!("{name}"),
            };
            assert_eq!(color_of(token, Mode::Light).rgb, base, "{}", token.name());
            seen += 1;
        }
        assert!(seen > 0);
    }

    fn token_of<'a>(tokens: &'a Tokens, text: &str) -> &'a Token {
        token(tokens, text)
    }
}
