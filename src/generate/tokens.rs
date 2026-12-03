//! The tokens of one source, in the order the source has them, and what each comes to in each
//! theme. An emitter reads these types and parses nothing.
//!
//! A `Tokens` comes from `source::parse` only, and it holds what that reader checked: every alias
//! names a token, no alias goes in a circle, each alias gives the type its place needs, and the
//! layers follow their rules. So an emitter never meets an alias that points at nothing, and
//! `Token::value` has no failing case.

use std::collections::{BTreeSet, HashMap};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Layer {
    Raw,
    Semantic,
}

impl Layer {
    pub const ALL: [Layer; 2] = [Layer::Raw, Layer::Semantic];

    pub fn name(self) -> &'static str {
        match self {
            Layer::Raw => "raw",
            Layer::Semantic => "semantic",
        }
    }

    pub fn from_name(name: &str) -> Option<Layer> {
        Layer::ALL.into_iter().find(|layer| layer.name() == name)
    }
}

/// A theme that a token can have its own value in. A token with no dark value has its light value
/// in both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mode {
    Light,
    Dark,
}

impl Mode {
    pub const ALL: [Mode; 2] = [Mode::Light, Mode::Dark];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Light => "light",
            Mode::Dark => "dark",
        }
    }
}

/// The types of the format that the reader takes, named as the format names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Color,
    Dimension,
    FontFamily,
    FontWeight,
    Number,
    Shadow,
    Typography,
}

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::Color,
        Kind::Dimension,
        Kind::FontFamily,
        Kind::FontWeight,
        Kind::Number,
        Kind::Shadow,
        Kind::Typography,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Color => "color",
            Kind::Dimension => "dimension",
            Kind::FontFamily => "fontFamily",
            Kind::FontWeight => "fontWeight",
            Kind::Number => "number",
            Kind::Shadow => "shadow",
            Kind::Typography => "typography",
        }
    }

    pub fn from_name(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

/// Where a token or a group sits: its layer, then the names below it. `raw.color.paper.50` is the
/// layer `raw` and the names `color`, `paper` and `50`. A group may have no names (the layer
/// itself), and a token has at least one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TokenPath {
    layer: Layer,
    names: Vec<String>,
}

impl TokenPath {
    pub fn of_layer(layer: Layer) -> TokenPath {
        TokenPath {
            layer,
            names: Vec::new(),
        }
    }

    pub fn child(&self, name: &str) -> TokenPath {
        let mut names = self.names.clone();
        names.push(name.to_owned());
        TokenPath {
            layer: self.layer,
            names,
        }
    }

    /// `raw.color.paper.50` as the dotted name that an alias holds, or none when the text starts
    /// with no layer or names no token below one.
    pub fn parse(text: &str) -> Option<TokenPath> {
        let mut parts = text.split('.');
        let layer = Layer::from_name(parts.next()?)?;
        let names: Vec<String> = parts.map(str::to_owned).collect();
        (!names.is_empty()).then_some(TokenPath { layer, names })
    }

    pub fn layer(&self) -> Layer {
        self.layer
    }

    /// The number of parts, the layer being the first.
    pub fn depth(&self) -> usize {
        self.names.len() + 1
    }

    /// The part at `at`, where 0 is the layer.
    pub fn nth(&self, at: usize) -> Option<&str> {
        match at {
            0 => Some(self.layer.name()),
            _ => self.names.get(at - 1).map(String::as_str),
        }
    }

    pub fn last(&self) -> &str {
        self.names
            .last()
            .map_or_else(|| self.layer.name(), String::as_str)
    }

    /// The first `len` parts, `len` being at least 1.
    pub fn prefix(&self, len: usize) -> TokenPath {
        TokenPath {
            layer: self.layer,
            names: self
                .names
                .iter()
                .take(len.saturating_sub(1))
                .cloned()
                .collect(),
        }
    }

    /// Whether the path starts with these parts, the layer being the first.
    pub fn starts_with(&self, parts: &[&str]) -> bool {
        parts.len() <= self.depth()
            && parts
                .iter()
                .enumerate()
                .all(|(at, p)| self.nth(at) == Some(p))
    }

    /// The names below the layer.
    pub fn names(&self) -> &[String] {
        &self.names
    }
}

impl fmt::Display for TokenPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.layer.name())?;
        self.names.iter().try_for_each(|name| write!(f, ".{name}"))
    }
}

/// A token of one `Tokens`, by its place in the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TokenId(usize);

impl TokenId {
    pub(super) fn new(at: usize) -> TokenId {
        TokenId(at)
    }

    pub(super) fn at(self) -> usize {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub rgb: [u8; 3],
    /// From 0 to 1.
    pub alpha: f64,
}

impl Color {
    pub fn hex(&self) -> String {
        let [r, g, b] = self.rgb;
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    pub fn is_opaque(&self) -> bool {
        self.alpha == 1.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Px,
    Rem,
}

impl Unit {
    pub const ALL: [Unit; 2] = [Unit::Px, Unit::Rem];

    pub fn name(self) -> &'static str {
        match self {
            Unit::Px => "px",
            Unit::Rem => "rem",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dimension {
    pub value: f64,
    pub unit: Unit,
}

/// The names of a font stack, in order, at least one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFamily(Vec<String>);

impl FontFamily {
    pub fn new(names: Vec<String>) -> Option<FontFamily> {
        (!names.is_empty() && names.iter().all(|name| !name.is_empty()))
            .then_some(FontFamily(names))
    }

    pub fn names(&self) -> &[String] {
        &self.0
    }
}

/// A whole number from 1 to 1000.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FontWeight(u16);

impl FontWeight {
    pub fn new(value: i64) -> Option<FontWeight> {
        u16::try_from(value)
            .ok()
            .filter(|weight| (1..=1000).contains(weight))
            .map(FontWeight)
    }

    pub fn get(self) -> u16 {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShadowLayer {
    pub color: Color,
    pub offset_x: Dimension,
    pub offset_y: Dimension,
    pub blur: Dimension,
    pub spread: Dimension,
    pub inset: bool,
}

/// A text style with nothing left to resolve.
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    pub family: FontFamily,
    pub size: Dimension,
    pub weight: FontWeight,
    pub line_height: Dimension,
}

/// What a token comes to when every alias is replaced by what it names, for a token that is
/// one value of a custom property.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Color(Color),
    Dimension(Dimension),
    FontFamily(FontFamily),
    FontWeight(FontWeight),
    Number(f64),
    /// The layers, at least one.
    Shadow(Vec<ShadowLayer>),
}

impl Value {
    pub fn kind(&self) -> Kind {
        match self {
            Value::Color(_) => Kind::Color,
            Value::Dimension(_) => Kind::Dimension,
            Value::FontFamily(_) => Kind::FontFamily,
            Value::FontWeight(_) => Kind::FontWeight,
            Value::Number(_) => Kind::Number,
            Value::Shadow(_) => Kind::Shadow,
        }
    }
}

/// What a token comes to: a value, or a text style, which is a class and no custom property.
#[derive(Debug, Clone, PartialEq)]
pub enum Resolved {
    Value(Value),
    Style(Style),
}

impl Resolved {
    pub fn kind(&self) -> Kind {
        match self {
            Resolved::Value(value) => value.kind(),
            Resolved::Style(_) => Kind::Typography,
        }
    }
}

/// A place in a composite value: a value of its own, or the name of a token.
#[derive(Debug, Clone, PartialEq)]
pub enum Part<T> {
    Own(T),
    Alias(TokenId),
}

impl<T> Part<T> {
    /// The token the place names, if it names one.
    pub fn alias(&self) -> Option<TokenId> {
        match self {
            Part::Alias(id) => Some(*id),
            Part::Own(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShadowLayerParts {
    pub color: Part<Color>,
    pub offset_x: Part<Dimension>,
    pub offset_y: Part<Dimension>,
    pub blur: Part<Dimension>,
    pub spread: Part<Dimension>,
    pub inset: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StyleParts {
    pub family: Part<FontFamily>,
    pub size: Part<Dimension>,
    pub weight: Part<FontWeight>,
    pub line_height: Part<Dimension>,
}

/// What a token holds in one theme, as the source wrote it: a value of its own, or an alias.
#[derive(Debug, Clone, PartialEq)]
pub enum Declared {
    Alias(TokenId),
    Color(Color),
    Dimension(Dimension),
    FontFamily(FontFamily),
    FontWeight(FontWeight),
    Number(f64),
    Shadow(Vec<ShadowLayerParts>),
    Style(StyleParts),
}

impl Declared {
    /// The tokens named directly in the value, with none of the ones they name in turn.
    pub fn aliases(&self) -> Vec<TokenId> {
        match self {
            Declared::Alias(id) => vec![*id],
            Declared::Shadow(layers) => layers
                .iter()
                .flat_map(|layer| {
                    [
                        layer.color.alias(),
                        layer.offset_x.alias(),
                        layer.offset_y.alias(),
                        layer.blur.alias(),
                        layer.spread.alias(),
                    ]
                })
                .flatten()
                .collect(),
            Declared::Style(style) => [
                style.family.alias(),
                style.size.alias(),
                style.weight.alias(),
                style.line_height.alias(),
            ]
            .into_iter()
            .flatten()
            .collect(),
            _ => Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    id: TokenId,
    pub path: TokenPath,
    pub description: String,
    declared: Declared,
    declared_dark: Option<Declared>,
    light: Resolved,
    dark: Resolved,
}

impl Token {
    pub(super) fn new(
        id: TokenId,
        path: TokenPath,
        description: String,
        declared: (Declared, Option<Declared>),
        resolved: (Resolved, Resolved),
    ) -> Token {
        Token {
            id,
            path,
            description,
            declared: declared.0,
            declared_dark: declared.1,
            light: resolved.0,
            dark: resolved.1,
        }
    }

    pub fn id(&self) -> TokenId {
        self.id
    }

    pub fn kind(&self) -> Kind {
        self.light.kind()
    }

    /// `semantic.bg.page`.
    pub fn name(&self) -> String {
        self.path.to_string()
    }

    /// Whether the token needs a value of its own in the dark theme: the source gives it one, or
    /// it names a token whose value is not the same in both themes.
    pub fn is_themed(&self) -> bool {
        self.declared_dark.is_some() || self.light != self.dark
    }

    /// What the source holds for the theme: the dark value if it has one and the theme is dark,
    /// the light value otherwise.
    pub fn declared(&self, mode: Mode) -> &Declared {
        match (mode, &self.declared_dark) {
            (Mode::Dark, Some(dark)) => dark,
            _ => &self.declared,
        }
    }

    /// What the token comes to in the theme, with every alias followed in that theme. A token
    /// with no dark value of its own can still differ between themes, by naming a token that has
    /// one.
    pub fn value(&self, mode: Mode) -> &Resolved {
        match mode {
            Mode::Light => &self.light,
            Mode::Dark => &self.dark,
        }
    }

    /// The value in the theme, unless the token is a text style.
    pub fn plain(&self, mode: Mode) -> Option<&Value> {
        match self.value(mode) {
            Resolved::Value(value) => Some(value),
            Resolved::Style(_) => None,
        }
    }

    /// A text style as the source wrote it, beside what it comes to. A style has one value in
    /// every theme.
    pub fn text_style(&self) -> Option<(&StyleParts, &Style)> {
        match (&self.declared, &self.light) {
            (Declared::Style(parts), Resolved::Style(style)) => Some((parts, style)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Tokens {
    tokens: Vec<Token>,
    groups: HashMap<TokenPath, String>,
    index: HashMap<TokenPath, TokenId>,
}

impl Tokens {
    pub(super) fn new(tokens: Vec<Token>, groups: HashMap<TokenPath, String>) -> Tokens {
        let index = tokens
            .iter()
            .map(|token| (token.path.clone(), token.id))
            .collect();
        Tokens {
            tokens,
            groups,
            index,
        }
    }

    /// Every token, in the order of the source.
    pub fn all(&self) -> &[Token] {
        &self.tokens
    }

    pub fn layer(&self, layer: Layer) -> impl Iterator<Item = &Token> {
        self.tokens
            .iter()
            .filter(move |token| token.path.layer() == layer)
    }

    /// The token of an id that this `Tokens` gave out.
    pub fn token(&self, id: TokenId) -> &Token {
        &self.tokens[id.at()]
    }

    pub fn find(&self, path: &TokenPath) -> Option<&Token> {
        self.index.get(path).map(|id| self.token(*id))
    }

    /// The `$description` of a group, such as a layer or a color family.
    pub fn group_description(&self, path: &TokenPath) -> Option<&str> {
        self.groups.get(path).map(String::as_str)
    }

    /// Every token the token's value reaches through aliases in the theme, however deep.
    pub fn references(&self, token: &Token, mode: Mode) -> BTreeSet<TokenId> {
        let mut found = BTreeSet::new();
        let mut pending = token.declared(mode).aliases();
        while let Some(id) = pending.pop() {
            if found.insert(id) {
                pending.extend(self.token(id).declared(mode).aliases());
            }
        }
        found
    }
}
