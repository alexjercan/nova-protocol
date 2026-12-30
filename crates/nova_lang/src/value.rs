//! The serde bridge between a Rust value and a `.nova` call value.
//!
//! A scenario action, filter, world or watch is written in `.nova` as the
//! value its runtime type serializes to, so the language carries the whole
//! runtime vocabulary without one hand-written verb per type:
//!
//! | Rust (serde)                     | `.nova`                             |
//! |----------------------------------|-------------------------------------|
//! | struct, map                      | record `{ name = value, ... }`      |
//! | unit variant `Victory`           | identifier `victory`                |
//! | newtype variant of a struct      | call `spawn_scenario_object(a = 1)` |
//! | other newtype or tuple variant   | call `amount(5)`                    |
//! | struct variant                   | call `prototype(id = "base/x")`     |
//! | sequence                         | list `[a, b]`                       |
//! | tuple of three numbers           | vector `(x, y, z)`                  |
//! | other tuple                      | tuple `(a, b, c, d)`                |
//! | `None`                           | identifier `none`                   |
//! | `Some(v)`                        | `v`                                 |
//!
//! A variant name is matched by its snake case (`SetAILeash` is
//! `set_ai_leash`). Reading is driven by the target type, so a string field
//! takes a string, a slash ID or a bare identifier as written. A record or
//! call field the target struct does not have is refused. A struct call
//! takes leading positional arguments as its first fields in declaration
//! order: `outcome(victory, message = "...")`.
//!
//! A [`VariantSurface`] gives a variant a `.nova` spelling other than its
//! serde form - `objective(text = ...)` for a runtime `message` field - at
//! every depth the variant is written, both ways.
//! A [`StructSurface`] does the same for a struct's fields: a section patch
//! writes the runtime `health` as `integrity`, and refuses `health`. Both
//! live in the [`Surface`] a bridge call reads and writes with.

use std::{borrow::Cow, fmt};

use serde::{
    de::{self, DeserializeSeed, IntoDeserializer, Visitor},
    ser::{self, Serialize},
};

use crate::{
    ast::{CallArg, CallArgValue, CallExpr},
    lexer::Span,
};

/// Why a value did not convert: a type the bridge has no `.nova` form for,
/// or a `.nova` value that does not fit the target type. The message names
/// the path to the failed field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueError(pub String);

impl fmt::Display for ValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ValueError {}

impl ser::Error for ValueError {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        Self(msg.to_string())
    }
}

impl de::Error for ValueError {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        Self(msg.to_string())
    }
}

impl ValueError {
    fn at(self, place: impl fmt::Display) -> Self {
        Self(format!("{place}: {}", self.0))
    }
}

/// The `.nova` spelling of one runtime enum variant's payload fields, where
/// it is not their serde form. Field names here are the runtime ones.
#[derive(Clone, Copy, Debug)]
pub struct VariantSurface {
    /// The serde name of the enum (`EventActionConfig`).
    pub enum_name: &'static str,
    /// The serde name of the variant (`Objective`).
    pub variant: &'static str,
    /// `(runtime field, written name)`: `("message", "text")`.
    pub renames: &'static [(&'static str, &'static str)],
    /// `(runtime field, text)`: a string field that may be left out, and
    /// reads as `text` when it is. Written only when it is not `text`.
    pub default_texts: &'static [(&'static str, &'static str)],
    /// `(runtime field, word, text)`: the string `text` is written as the
    /// bare word `word` (`type = ship`).
    pub words: &'static [(&'static str, &'static str, &'static str)],
    /// Number fields of seconds, written as durations (`dwell = 4s`).
    pub durations: &'static [&'static str],
}

impl VariantSurface {
    fn written<'a>(&'a self, field: &'a str) -> &'a str {
        self.renames
            .iter()
            .find(|(runtime, _)| *runtime == field)
            .map_or(field, |(_, written)| written)
    }

    fn runtime<'a>(&'a self, written: &'a str) -> &'a str {
        self.renames
            .iter()
            .find(|(_, name)| *name == written)
            .map_or(written, |(runtime, _)| runtime)
    }

    /// The runtime fields of named `args` as written: renamed back, words
    /// read as their text. A positional argument stays as written until the
    /// struct read names its field ([`Self::read_value`]).
    fn read<'a>(&'a self, args: &'a [CallArg]) -> Vec<Arg<'a>> {
        args.iter()
            .map(|arg| match arg.name.as_deref() {
                None => Arg::written(arg),
                Some(name) => {
                    let field = self.runtime(name);
                    Arg {
                        name: Some(field),
                        value: self.read_value(field, &arg.value),
                    }
                }
            })
            .collect()
    }

    /// `value` of runtime `field` with a written word read as its text.
    fn read_value<'a>(&self, field: &str, value: &'a CallArgValue) -> Cow<'a, CallArgValue> {
        let CallArgValue::Ident(word) = value else {
            return Cow::Borrowed(value);
        };
        self.words
            .iter()
            .find(|(runtime, written, _)| *runtime == field && written == word)
            .map_or(Cow::Borrowed(value), |(_, _, text)| {
                Cow::Owned(CallArgValue::Str((*text).to_owned()))
            })
    }

    /// Fill each left-out default text field of `entries`.
    fn fill_defaults<'a>(&'a self, entries: &mut Vec<(&'a str, Cow<'a, CallArgValue>)>) {
        for (field, text) in self.default_texts {
            if !entries.iter().any(|(key, _)| key == field) {
                let text = CallArgValue::Str((*text).to_owned());
                entries.push((field, Cow::Owned(text)));
            }
        }
    }

    /// `args` of runtime fields in their written spelling.
    fn write(&self, args: Vec<CallArg>) -> Vec<CallArg> {
        args.into_iter()
            .filter_map(|arg| {
                let Some(field) = arg.name.as_deref() else {
                    return Some(arg);
                };
                if let CallArgValue::Str(text) = &arg.value {
                    if self
                        .default_texts
                        .iter()
                        .any(|(runtime, default)| *runtime == field && default == text)
                    {
                        return None;
                    }
                }
                let value = match arg.value {
                    CallArgValue::Str(text) => self
                        .words
                        .iter()
                        .find(|(runtime, _, word_text)| *runtime == field && *word_text == text)
                        .map_or(CallArgValue::Str(text), |(_, word, _)| {
                            CallArgValue::Ident((*word).to_owned())
                        }),
                    CallArgValue::Float(secs) if self.durations.contains(&field) => {
                        CallArgValue::DurationSecs(secs)
                    }
                    CallArgValue::Int(secs) if self.durations.contains(&field) => {
                        CallArgValue::DurationSecs(secs as f64)
                    }
                    value => value,
                };
                Some(CallArg {
                    name: Some(self.written(field).to_owned()),
                    value,
                })
            })
            .collect()
    }
}

/// The `.nova` spelling of one runtime struct's fields, where it is not their
/// serde form, at every depth the struct is written. Field names here are the
/// runtime ones.
///
/// The runtime name of a renamed field is refused where the struct is read,
/// so the serde name never becomes a second spelling.
#[derive(Clone, Copy, Debug)]
pub struct StructSurface {
    /// The serde name of the struct (`SectionConfigPatch`).
    pub struct_name: &'static str,
    /// `(runtime field, written name)`: `("health", "integrity")`.
    pub renames: &'static [(&'static str, &'static str)],
}

impl StructSurface {
    fn written<'a>(&'a self, field: &'a str) -> &'a str {
        self.renames
            .iter()
            .find(|(runtime, _)| *runtime == field)
            .map_or(field, |(_, written)| written)
    }

    /// The runtime field of `fields` that `key` is written for. A key that is
    /// not a written field is refused, the runtime name of a renamed field
    /// included.
    fn read(&self, key: &str, fields: &[&'static str]) -> Result<&'static str, ValueError> {
        fields
            .iter()
            .find(|field| self.written(field) == key)
            .copied()
            .ok_or_else(|| unknown_field(key, fields.iter().map(|field| self.written(field))))
    }

    /// `fields` of runtime names in their written spelling.
    fn write(&self, fields: Vec<(String, CallArgValue)>) -> Vec<(String, CallArgValue)> {
        fields
            .into_iter()
            .map(|(field, value)| (self.written(&field).to_owned(), value))
            .collect()
    }
}

/// Every `.nova` spelling a value bridge reads and writes where it is not the
/// serde form: per enum variant and per struct.
#[derive(Clone, Copy, Debug)]
pub struct Surface {
    /// Variant payload spellings.
    pub variants: &'static [VariantSurface],
    /// Struct field spellings.
    pub structs: &'static [StructSurface],
}

impl Surface {
    /// Every value in its serde form.
    pub const SERDE: Self = Self {
        variants: &[],
        structs: &[],
    };

    fn variant(&self, enum_name: &str, variant: &str) -> Option<&'static VariantSurface> {
        self.variants
            .iter()
            .find(|entry| entry.enum_name == enum_name && entry.variant == variant)
    }

    fn structure(&self, struct_name: &str) -> Option<&'static StructSurface> {
        self.structs
            .iter()
            .find(|entry| entry.struct_name == struct_name)
    }
}

fn unknown_field<'a>(key: &str, fields: impl Iterator<Item = &'a str>) -> ValueError {
    ValueError(format!(
        "unknown field `{key}`, expected one of {}",
        fields.collect::<Vec<_>>().join(", ")
    ))
}

/// The snake-case `.nova` name of a Rust variant name: `SetAILeash` is
/// `set_ai_leash`, `KeyW` is `key_w`.
pub fn snake_case(name: &str) -> String {
    snake_chars(name).collect()
}

/// The characters of [`snake_case`]. Reading an enum compares a written name
/// with every variant, so the comparison must not build a string for each.
fn snake_chars(name: &str) -> impl Iterator<Item = char> + '_ {
    let mut chars = name.chars().peekable();
    let mut prev: Option<char> = None;
    std::iter::from_fn(move || {
        let c = chars.next()?;
        let before = prev.replace(c);
        let breaks = c.is_uppercase()
            && (before.is_some_and(|p| p.is_lowercase() || p.is_ascii_digit())
                || (before.is_some_and(char::is_uppercase)
                    && chars.peek().is_some_and(|n| n.is_lowercase())));
        Some((breaks, c))
    })
    .flat_map(|(breaks, c)| breaks.then_some('_').into_iter().chain(c.to_lowercase()))
}

fn is_bare_key(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !matches!(text, "true" | "false")
}

// ---- Rust -> .nova ----

/// Serialize `value` to the `.nova` value it is written as, each variant
/// in `surface` in its own spelling.
///
/// # Errors
/// `value` holds a type with no `.nova` form: bytes, an integer past
/// `i64`, or a map key that is not a string or a number.
pub fn to_value<T: Serialize + ?Sized>(
    value: &T,
    surface: &Surface,
) -> Result<CallArgValue, ValueError> {
    value.serialize(ValueSerializer { surface })
}

/// Serialize an enum `value` as a call, for a place only a call fills (a
/// handler's filter or action, a scenario world): a unit variant writes
/// `halt()`.
///
/// # Errors
/// `value` has no `.nova` form ([`to_value`]) or is not an enum.
pub fn to_variant_call<T: Serialize + ?Sized>(
    value: &T,
    surface: &Surface,
) -> Result<CallExpr, ValueError> {
    match to_value(value, surface)? {
        CallArgValue::Call(call) => Ok(call),
        CallArgValue::Ident(name) => Ok(self::call(&name, Vec::new())),
        other => Err(ValueError(format!(
            "expected an enum variant, found {}",
            kind(&other)
        ))),
    }
}

fn call(name: &str, args: Vec<CallArg>) -> CallExpr {
    CallExpr {
        name: name.to_owned(),
        args,
        span: Span::default(),
    }
}

fn payload_args(payload: CallArgValue) -> Vec<CallArg> {
    match payload {
        CallArgValue::Record(fields) if fields.iter().all(|(key, _)| is_bare_key(key)) => fields
            .into_iter()
            .map(|(name, value)| CallArg {
                name: Some(name),
                value,
            })
            .collect(),
        value => vec![CallArg { name: None, value }],
    }
}

fn shortest_f32(value: f32) -> f64 {
    value.to_string().parse().unwrap_or(f64::from(value))
}

fn number(value: &CallArgValue) -> Option<f64> {
    match value {
        CallArgValue::Int(i) => Some(*i as f64),
        CallArgValue::Float(f) => Some(*f),
        _ => None,
    }
}

fn tuple(items: Vec<CallArgValue>) -> CallArgValue {
    match items.as_slice() {
        [x, y, z] => match (number(x), number(y), number(z)) {
            (Some(x), Some(y), Some(z)) => CallArgValue::Vec3([x, y, z]),
            _ => CallArgValue::Tuple(items),
        },
        _ => CallArgValue::Tuple(items),
    }
}

struct ValueSerializer<'s> {
    surface: &'s Surface,
}

impl<'s> ser::Serializer for ValueSerializer<'s> {
    type Ok = CallArgValue;
    type Error = ValueError;
    type SerializeSeq = SeqSerializer<'s>;
    type SerializeTuple = SeqSerializer<'s>;
    type SerializeTupleStruct = SeqSerializer<'s>;
    type SerializeTupleVariant = SeqSerializer<'s>;
    type SerializeMap = RecordSerializer<'s>;
    type SerializeStruct = RecordSerializer<'s>;
    type SerializeStructVariant = RecordSerializer<'s>;

    fn serialize_bool(self, v: bool) -> Result<CallArgValue, ValueError> {
        Ok(CallArgValue::Bool(v))
    }
    fn serialize_i8(self, v: i8) -> Result<CallArgValue, ValueError> {
        Ok(CallArgValue::Int(v.into()))
    }
    fn serialize_i16(self, v: i16) -> Result<CallArgValue, ValueError> {
        Ok(CallArgValue::Int(v.into()))
    }
    fn serialize_i32(self, v: i32) -> Result<CallArgValue, ValueError> {
        Ok(CallArgValue::Int(v.into()))
    }
    fn serialize_i64(self, v: i64) -> Result<CallArgValue, ValueError> {
        Ok(CallArgValue::Int(v))
    }
    fn serialize_u8(self, v: u8) -> Result<CallArgValue, ValueError> {
        Ok(CallArgValue::Int(v.into()))
    }
    fn serialize_u16(self, v: u16) -> Result<CallArgValue, ValueError> {
        Ok(CallArgValue::Int(v.into()))
    }
    fn serialize_u32(self, v: u32) -> Result<CallArgValue, ValueError> {
        Ok(CallArgValue::Int(v.into()))
    }
    fn serialize_u64(self, v: u64) -> Result<CallArgValue, ValueError> {
        i64::try_from(v)
            .map(CallArgValue::Int)
            .map_err(|_| ValueError(format!("{v} is past the largest .nova integer")))
    }
    fn serialize_f32(self, v: f32) -> Result<CallArgValue, ValueError> {
        Ok(CallArgValue::Float(shortest_f32(v)))
    }
    fn serialize_f64(self, v: f64) -> Result<CallArgValue, ValueError> {
        Ok(CallArgValue::Float(v))
    }
    fn serialize_char(self, v: char) -> Result<CallArgValue, ValueError> {
        Ok(CallArgValue::Str(v.to_string()))
    }
    fn serialize_str(self, v: &str) -> Result<CallArgValue, ValueError> {
        Ok(CallArgValue::Str(v.to_owned()))
    }
    fn serialize_bytes(self, _: &[u8]) -> Result<CallArgValue, ValueError> {
        Err(ValueError("bytes have no .nova form".to_owned()))
    }
    fn serialize_none(self) -> Result<CallArgValue, ValueError> {
        Ok(CallArgValue::Ident("none".to_owned()))
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<CallArgValue, ValueError> {
        value.serialize(self)
    }
    fn serialize_unit(self) -> Result<CallArgValue, ValueError> {
        Ok(CallArgValue::Tuple(Vec::new()))
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<CallArgValue, ValueError> {
        self.serialize_unit()
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
    ) -> Result<CallArgValue, ValueError> {
        Ok(CallArgValue::Ident(snake_case(variant)))
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<CallArgValue, ValueError> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        _: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<CallArgValue, ValueError> {
        let payload = to_value(value, self.surface).map_err(|error| error.at(variant))?;
        let mut args = payload_args(payload);
        if let Some(surface) = self.surface.variant(name, variant) {
            args = surface.write(args);
        }
        Ok(CallArgValue::Call(call(&snake_case(variant), args)))
    }
    fn serialize_seq(self, len: Option<usize>) -> Result<SeqSerializer<'s>, ValueError> {
        Ok(SeqSerializer::new(SeqShape::List, len, self.surface))
    }
    fn serialize_tuple(self, len: usize) -> Result<SeqSerializer<'s>, ValueError> {
        Ok(SeqSerializer::new(SeqShape::Tuple, Some(len), self.surface))
    }
    fn serialize_tuple_struct(
        self,
        _: &'static str,
        len: usize,
    ) -> Result<SeqSerializer<'s>, ValueError> {
        self.serialize_tuple(len)
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<SeqSerializer<'s>, ValueError> {
        Ok(SeqSerializer::new(
            SeqShape::Variant(variant),
            Some(len),
            self.surface,
        ))
    }
    fn serialize_map(self, len: Option<usize>) -> Result<RecordSerializer<'s>, ValueError> {
        Ok(RecordSerializer::new(None, len, true, self.surface))
    }
    fn serialize_struct(
        self,
        name: &'static str,
        len: usize,
    ) -> Result<RecordSerializer<'s>, ValueError> {
        let mut record = RecordSerializer::new(None, Some(len), false, self.surface);
        record.structure = self.surface.structure(name);
        Ok(record)
    }
    fn serialize_struct_variant(
        self,
        name: &'static str,
        _: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<RecordSerializer<'s>, ValueError> {
        Ok(RecordSerializer::new(
            Some((name, variant)),
            Some(len),
            false,
            self.surface,
        ))
    }
}

enum SeqShape {
    List,
    Tuple,
    Variant(&'static str),
}

struct SeqSerializer<'s> {
    shape: SeqShape,
    items: Vec<CallArgValue>,
    surface: &'s Surface,
}

impl<'s> SeqSerializer<'s> {
    fn new(shape: SeqShape, len: Option<usize>, surface: &'s Surface) -> Self {
        Self {
            shape,
            items: Vec::with_capacity(len.unwrap_or(0)),
            surface,
        }
    }

    fn push<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), ValueError> {
        let index = self.items.len();
        self.items
            .push(to_value(value, self.surface).map_err(|error| error.at(format!("[{index}]")))?);
        Ok(())
    }

    fn finish(self) -> CallArgValue {
        match self.shape {
            SeqShape::List => CallArgValue::List(self.items),
            SeqShape::Tuple => tuple(self.items),
            SeqShape::Variant(variant) => CallArgValue::Call(call(
                &snake_case(variant),
                self.items
                    .into_iter()
                    .map(|value| CallArg { name: None, value })
                    .collect(),
            )),
        }
    }
}

impl ser::SerializeSeq for SeqSerializer<'_> {
    type Ok = CallArgValue;
    type Error = ValueError;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), ValueError> {
        self.push(value)
    }
    fn end(self) -> Result<CallArgValue, ValueError> {
        Ok(self.finish())
    }
}

impl ser::SerializeTuple for SeqSerializer<'_> {
    type Ok = CallArgValue;
    type Error = ValueError;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), ValueError> {
        self.push(value)
    }
    fn end(self) -> Result<CallArgValue, ValueError> {
        Ok(self.finish())
    }
}

impl ser::SerializeTupleStruct for SeqSerializer<'_> {
    type Ok = CallArgValue;
    type Error = ValueError;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), ValueError> {
        self.push(value)
    }
    fn end(self) -> Result<CallArgValue, ValueError> {
        Ok(self.finish())
    }
}

impl ser::SerializeTupleVariant for SeqSerializer<'_> {
    type Ok = CallArgValue;
    type Error = ValueError;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), ValueError> {
        self.push(value)
    }
    fn end(self) -> Result<CallArgValue, ValueError> {
        Ok(self.finish())
    }
}

struct RecordSerializer<'s> {
    variant: Option<(&'static str, &'static str)>,
    /// The spelling of the struct this record is, if it has its own.
    structure: Option<&'static StructSurface>,
    fields: Vec<(String, CallArgValue)>,
    key: Option<String>,
    // A map's entries are sorted by key, so a hash map writes the same
    // `.nova` every run; a struct keeps its declared field order.
    sorted: bool,
    surface: &'s Surface,
}

impl<'s> RecordSerializer<'s> {
    fn new(
        variant: Option<(&'static str, &'static str)>,
        len: Option<usize>,
        sorted: bool,
        surface: &'s Surface,
    ) -> Self {
        Self {
            variant,
            structure: None,
            fields: Vec::with_capacity(len.unwrap_or(0)),
            key: None,
            sorted,
            surface,
        }
    }

    fn field<T: Serialize + ?Sized>(&mut self, key: String, value: &T) -> Result<(), ValueError> {
        let value = to_value(value, self.surface).map_err(|error| error.at(&key))?;
        self.fields.push((key, value));
        Ok(())
    }

    fn finish(mut self) -> CallArgValue {
        if self.sorted {
            self.fields.sort_by(|(a, _), (b, _)| a.cmp(b));
        }
        match self.variant {
            None => CallArgValue::Record(match self.structure {
                Some(structure) => structure.write(self.fields),
                None => self.fields,
            }),
            Some((name, variant)) => {
                let mut args: Vec<CallArg> = self
                    .fields
                    .into_iter()
                    .map(|(name, value)| CallArg {
                        name: Some(name),
                        value,
                    })
                    .collect();
                if let Some(surface) = self.surface.variant(name, variant) {
                    args = surface.write(args);
                }
                CallArgValue::Call(call(&snake_case(variant), args))
            }
        }
    }
}

impl ser::SerializeMap for RecordSerializer<'_> {
    type Ok = CallArgValue;
    type Error = ValueError;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), ValueError> {
        self.key = Some(match to_value(key, self.surface)? {
            CallArgValue::Str(key) | CallArgValue::Ident(key) => key,
            CallArgValue::Int(key) => key.to_string(),
            other => return Err(ValueError(format!("map key {other:?} has no .nova form"))),
        });
        Ok(())
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), ValueError> {
        let key = self
            .key
            .take()
            .ok_or_else(|| ValueError("map value before its key".to_owned()))?;
        self.field(key, value)
    }
    fn end(self) -> Result<CallArgValue, ValueError> {
        Ok(self.finish())
    }
}

impl ser::SerializeStruct for RecordSerializer<'_> {
    type Ok = CallArgValue;
    type Error = ValueError;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), ValueError> {
        self.field(key.to_owned(), value)
    }
    fn end(self) -> Result<CallArgValue, ValueError> {
        Ok(self.finish())
    }
}

impl ser::SerializeStructVariant for RecordSerializer<'_> {
    type Ok = CallArgValue;
    type Error = ValueError;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), ValueError> {
        self.field(key.to_owned(), value)
    }
    fn end(self) -> Result<CallArgValue, ValueError> {
        Ok(self.finish())
    }
}

// ---- .nova -> Rust ----

/// Read a `T` from the `.nova` value it is written as, each variant in
/// `surface` in its own spelling.
///
/// # Errors
/// `value` does not fit `T`; the message names the path to the field.
pub fn from_value<T: de::DeserializeOwned>(
    value: &CallArgValue,
    surface: &Surface,
) -> Result<T, ValueError> {
    T::deserialize(ValueDeserializer { value, surface })
}

/// One argument of a variant call as it is read: a named one by its runtime
/// field, its value borrowed unless the surface spells it differently.
struct Arg<'a> {
    name: Option<&'a str>,
    value: Cow<'a, CallArgValue>,
}

impl<'a> Arg<'a> {
    fn written(arg: &'a CallArg) -> Self {
        Self {
            name: arg.name.as_deref(),
            value: Cow::Borrowed(&arg.value),
        }
    }
}

/// The arguments of a variant call.
struct Payload<'a> {
    /// The written name of the variant.
    call: &'a str,
    args: Vec<Arg<'a>>,
    surface: Option<&'static VariantSurface>,
}

impl<'a> Payload<'a> {
    /// The struct record of the call: positional arguments first, each the
    /// next field of `fields`, then the named ones, then left-out defaults.
    fn record(
        self,
        fields: &[&'a str],
    ) -> Result<Vec<(&'a str, Cow<'a, CallArgValue>)>, ValueError> {
        let call = self.call;
        let count = self.args.len();
        let mut entries: Vec<(&'a str, Cow<'a, CallArgValue>)> = Vec::with_capacity(count);
        let mut named = false;
        for (index, arg) in self.args.into_iter().enumerate() {
            let (field, value) = match arg.name {
                Some(name) => {
                    named = true;
                    (name, arg.value)
                }
                None if named => {
                    return Err(ValueError(format!(
                        "`{call}`: a positional argument after a named one"
                    )))
                }
                None => {
                    let Some(field) = fields.get(index) else {
                        return Err(ValueError(format!(
                            "`{call}` takes at most {} arguments",
                            fields.len()
                        )));
                    };
                    let value = match (self.surface, arg.value) {
                        (Some(surface), Cow::Borrowed(value)) => surface.read_value(field, value),
                        (_, value) => value,
                    };
                    (*field, value)
                }
            };
            if entries.iter().any(|(key, _)| *key == field) {
                return Err(ValueError(format!("`{call}`: `{field}` is given twice")));
            }
            entries.push((field, value));
        }
        if let Some(surface) = self.surface {
            surface.fill_defaults(&mut entries);
        }
        Ok(entries)
    }

    /// The value the payload reads as when it is not a struct: its one
    /// positional argument, a record of only named arguments, or a tuple of
    /// the positional ones.
    fn into_value(self) -> Cow<'a, CallArgValue> {
        let mut args = self.args;
        if matches!(args.as_slice(), [Arg { name: None, .. }]) {
            return args.remove(0).value;
        }
        Cow::Owned(if args.iter().all(|arg| arg.name.is_some()) {
            CallArgValue::Record(
                args.into_iter()
                    .map(|arg| {
                        (
                            arg.name.unwrap_or_default().to_owned(),
                            arg.value.into_owned(),
                        )
                    })
                    .collect(),
            )
        } else {
            CallArgValue::Tuple(
                args.into_iter()
                    .filter(|arg| arg.name.is_none())
                    .map(|arg| arg.value.into_owned())
                    .collect(),
            )
        })
    }
}

/// Reads a struct from the record `entries`, their keys in the struct's own
/// spelling where it has one.
///
/// A key the struct does not have is refused: serde would skip it, and a
/// misspelled field would read as left out.
fn read_struct<'de, V: Visitor<'de>>(
    mut entries: Vec<(&str, &CallArgValue)>,
    structure: Option<&StructSurface>,
    fields: &'static [&'static str],
    surface: &Surface,
    visitor: V,
) -> Result<V::Value, ValueError> {
    for (key, _) in &mut entries {
        match structure {
            Some(structure) => *key = structure.read(key, fields)?,
            None if fields.contains(key) => {}
            None => return Err(unknown_field(key, fields.iter().copied())),
        }
    }
    visitor.visit_map(RecordReader {
        fields: entries.into_iter(),
        value: None,
        surface,
    })
}

/// Borrows the values of a [`Payload::record`].
fn borrowed<'a>(
    entries: &'a [(&'a str, Cow<'a, CallArgValue>)],
) -> Vec<(&'a str, &'a CallArgValue)> {
    entries
        .iter()
        .map(|(key, value)| (*key, value.as_ref()))
        .collect()
}

fn kind(value: &CallArgValue) -> &'static str {
    match value {
        CallArgValue::SlashId(_) => "a slash ID",
        CallArgValue::Ident(_) => "an identifier",
        CallArgValue::Str(_) => "a string",
        CallArgValue::Int(_) => "an integer",
        CallArgValue::Float(_) => "a number",
        CallArgValue::DurationSecs(_) => "a duration",
        CallArgValue::Percent(_) => "a percentage",
        CallArgValue::Bool(_) => "a boolean",
        CallArgValue::Vec3(_) => "a vector",
        CallArgValue::Tuple(_) => "a tuple",
        CallArgValue::List(_) => "a list",
        CallArgValue::Record(_) => "a record",
        CallArgValue::Call(_) => "a call",
        CallArgValue::Expr(_) => "an expression",
    }
}

#[derive(Clone, Copy)]
struct ValueDeserializer<'a> {
    value: &'a CallArgValue,
    surface: &'a Surface,
}

impl<'a> ValueDeserializer<'a> {
    fn expected(&self, what: &str) -> ValueError {
        ValueError(format!("expected {what}, found {}", kind(self.value)))
    }

    fn float(&self) -> Result<f64, ValueError> {
        match self.value {
            CallArgValue::Int(i) => Ok(*i as f64),
            CallArgValue::Float(f) | CallArgValue::DurationSecs(f) => Ok(*f),
            _ => Err(self.expected("a number")),
        }
    }

    fn integer(&self) -> Result<i128, ValueError> {
        match self.value {
            CallArgValue::Int(i) => Ok(i128::from(*i)),
            CallArgValue::Float(f) if f.fract() == 0.0 && f.abs() < 9.0e18 => Ok(*f as i128),
            _ => Err(self.expected("an integer")),
        }
    }

    fn text(&self) -> Result<&'a str, ValueError> {
        match self.value {
            CallArgValue::Str(s) | CallArgValue::Ident(s) => Ok(s),
            CallArgValue::SlashId(id) => Ok(id.as_str()),
            _ => Err(self.expected("a string")),
        }
    }
}

macro_rules! deserialize_integer {
    ($($method:ident => $visit:ident: $ty:ty),* $(,)?) => {
        $(
            fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
                let value = self.integer()?;
                let value = <$ty>::try_from(value)
                    .map_err(|_| ValueError(format!("{value} does not fit {}", stringify!($ty))))?;
                visitor.$visit(value)
            }
        )*
    };
}

impl<'de> de::Deserializer<'de> for ValueDeserializer<'_> {
    type Error = ValueError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
        match self.value {
            CallArgValue::Bool(b) => visitor.visit_bool(*b),
            CallArgValue::Int(i) => visitor.visit_i64(*i),
            CallArgValue::Float(f) | CallArgValue::DurationSecs(f) => visitor.visit_f64(*f),
            CallArgValue::Ident(s) if s == "none" => visitor.visit_none(),
            CallArgValue::Str(_) | CallArgValue::Ident(_) | CallArgValue::SlashId(_) => {
                visitor.visit_str(self.text()?)
            }
            CallArgValue::List(_) | CallArgValue::Tuple(_) | CallArgValue::Vec3(_) => {
                self.deserialize_seq(visitor)
            }
            CallArgValue::Record(_) => self.deserialize_map(visitor),
            _ => Err(self.expected("a plain value")),
        }
    }

    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
        match self.value {
            CallArgValue::Bool(b) => visitor.visit_bool(*b),
            _ => Err(self.expected("a boolean")),
        }
    }

    deserialize_integer! {
        deserialize_i8 => visit_i8: i8,
        deserialize_i16 => visit_i16: i16,
        deserialize_i32 => visit_i32: i32,
        deserialize_i64 => visit_i64: i64,
        deserialize_u8 => visit_u8: u8,
        deserialize_u16 => visit_u16: u16,
        deserialize_u32 => visit_u32: u32,
        deserialize_u64 => visit_u64: u64,
    }

    fn deserialize_f32<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
        visitor.visit_f32(self.float()? as f32)
    }

    fn deserialize_f64<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
        visitor.visit_f64(self.float()?)
    }

    fn deserialize_char<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
        let text = self.text()?;
        let mut chars = text.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => visitor.visit_char(c),
            _ => Err(ValueError(format!(
                "expected one character, found {text:?}"
            ))),
        }
    }

    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
        visitor.visit_str(self.text()?)
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
        self.deserialize_str(visitor)
    }

    fn deserialize_bytes<V: Visitor<'de>>(self, _: V) -> Result<V::Value, ValueError> {
        Err(ValueError("bytes have no .nova form".to_owned()))
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
        self.deserialize_bytes(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
        match self.value {
            CallArgValue::Ident(s) if s == "none" => visitor.visit_none(),
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
        match self.value {
            CallArgValue::Tuple(items) if items.is_empty() => visitor.visit_unit(),
            _ => Err(self.expected("`()`")),
        }
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, ValueError> {
        self.deserialize_unit(visitor)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, ValueError> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
        let axes;
        let items: &[CallArgValue] = match self.value {
            CallArgValue::List(items) | CallArgValue::Tuple(items) => items,
            CallArgValue::Vec3(v) => {
                axes = v.map(CallArgValue::Float);
                &axes
            }
            _ => return Err(self.expected("a list")),
        };
        visitor.visit_seq(SeqReader {
            items: items.iter(),
            index: 0,
            surface: self.surface,
        })
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        _: usize,
        visitor: V,
    ) -> Result<V::Value, ValueError> {
        self.deserialize_seq(visitor)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: usize,
        visitor: V,
    ) -> Result<V::Value, ValueError> {
        self.deserialize_seq(visitor)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
        match self.value {
            CallArgValue::Record(fields) => visitor.visit_map(RecordReader {
                fields: record_entries(fields).into_iter(),
                value: None,
                surface: self.surface,
            }),
            _ => Err(self.expected("a record")),
        }
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, ValueError> {
        let CallArgValue::Record(entries) = self.value else {
            return Err(self.expected("a record"));
        };
        read_struct(
            record_entries(entries),
            self.surface.structure(name),
            fields,
            self.surface,
            visitor,
        )
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, ValueError> {
        let (written, payload) = match self.value {
            CallArgValue::Ident(written) => (written.as_str(), None),
            CallArgValue::Call(call) => (call.name.as_str(), Some(call)),
            _ => return Err(self.expected(&format!("a `{name}` variant"))),
        };
        let mut matches = variants
            .iter()
            .filter(|variant| snake_chars(variant).eq(written.chars()));
        let variant = match (matches.next(), matches.next()) {
            (Some(variant), None) => *variant,
            (Some(_), Some(_)) => {
                return Err(ValueError(format!(
                    "`{written}` names more than one `{name}` variant"
                )))
            }
            (None, _) => {
                let known: Vec<String> = variants.iter().map(|v| snake_case(v)).collect();
                return Err(ValueError(format!(
                    "unknown `{name}` variant `{written}`, expected one of {}",
                    known.join(", ")
                )));
            }
        };
        let variant_surface = self.surface.variant(name, variant);
        let payload = payload.map(|call| Payload {
            call: &call.name,
            args: match variant_surface {
                Some(surface) => surface.read(&call.args),
                None => call.args.iter().map(Arg::written).collect(),
            },
            surface: variant_surface,
        });
        visitor
            .visit_enum(EnumReader {
                variant,
                payload,
                surface: self.surface,
            })
            .map_err(|error| error.at(written))
    }

    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
        self.deserialize_str(visitor)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
        visitor.visit_unit()
    }
}

/// Reads a newtype variant's payload. A struct reads the call's arguments as
/// its fields; everything else reads [`Payload::into_value`].
struct PayloadDeserializer<'a> {
    payload: Payload<'a>,
    surface: &'a Surface,
}

macro_rules! deserialize_payload_value {
    ($($method:ident($($arg:ident: $ty:ty),*)),* $(,)?) => {
        $(
            fn $method<V: Visitor<'de>>(
                self,
                $($arg: $ty,)*
                visitor: V,
            ) -> Result<V::Value, ValueError> {
                ValueDeserializer {
                    value: &self.payload.into_value(),
                    surface: self.surface,
                }
                .$method($($arg,)* visitor)
            }
        )*
    };
}

impl<'de> de::Deserializer<'de> for PayloadDeserializer<'_> {
    type Error = ValueError;

    deserialize_payload_value! {
        deserialize_any(),
        deserialize_bool(),
        deserialize_i8(),
        deserialize_i16(),
        deserialize_i32(),
        deserialize_i64(),
        deserialize_u8(),
        deserialize_u16(),
        deserialize_u32(),
        deserialize_u64(),
        deserialize_f32(),
        deserialize_f64(),
        deserialize_char(),
        deserialize_str(),
        deserialize_string(),
        deserialize_bytes(),
        deserialize_byte_buf(),
        deserialize_unit(),
        deserialize_unit_struct(name: &'static str),
        deserialize_seq(),
        deserialize_tuple(len: usize),
        deserialize_tuple_struct(name: &'static str, len: usize),
        deserialize_map(),
        deserialize_enum(name: &'static str, variants: &'static [&'static str]),
        deserialize_identifier(),
        deserialize_ignored_any(),
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
        match self.payload.args.as_slice() {
            [Arg { name: None, value }] if matches!(&**value, CallArgValue::Ident(s) if s == "none") => {
                visitor.visit_none()
            }
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, ValueError> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, ValueError> {
        let structure = self.surface.structure(name);
        // A positional argument takes the written name of its field, so the
        // struct's own spelling reads it like a named one.
        let written: Vec<&str> = fields
            .iter()
            .map(|field| structure.map_or(*field, |structure| structure.written(field)))
            .collect();
        let record = self.payload.record(&written)?;
        read_struct(borrowed(&record), structure, fields, self.surface, visitor)
    }
}

struct SeqReader<'a, I> {
    items: I,
    index: usize,
    surface: &'a Surface,
}

impl<'a, 'de, I: ExactSizeIterator<Item = &'a CallArgValue>> de::SeqAccess<'de>
    for SeqReader<'a, I>
{
    type Error = ValueError;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, ValueError> {
        let Some(item) = self.items.next() else {
            return Ok(None);
        };
        let index = self.index;
        self.index += 1;
        seed.deserialize(ValueDeserializer {
            value: item,
            surface: self.surface,
        })
        .map(Some)
        .map_err(|error| error.at(format!("[{index}]")))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.items.len())
    }
}

fn record_entries(fields: &[(String, CallArgValue)]) -> Vec<(&str, &CallArgValue)> {
    fields
        .iter()
        .map(|(key, value)| (key.as_str(), value))
        .collect()
}

struct RecordReader<'a> {
    fields: std::vec::IntoIter<(&'a str, &'a CallArgValue)>,
    value: Option<(&'a str, &'a CallArgValue)>,
    surface: &'a Surface,
}

impl<'de> de::MapAccess<'de> for RecordReader<'_> {
    type Error = ValueError;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, ValueError> {
        let Some(field) = self.fields.next() else {
            return Ok(None);
        };
        self.value = Some(field);
        let key = CallArgValue::Ident(field.0.to_owned());
        seed.deserialize(ValueDeserializer {
            value: &key,
            surface: self.surface,
        })
        .map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(
        &mut self,
        seed: V,
    ) -> Result<V::Value, ValueError> {
        let (key, value) = self
            .value
            .take()
            .ok_or_else(|| ValueError("record value before its key".to_owned()))?;
        seed.deserialize(ValueDeserializer {
            value,
            surface: self.surface,
        })
        .map_err(|error| error.at(key))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.fields.len())
    }
}

struct EnumReader<'a> {
    variant: &'static str,
    payload: Option<Payload<'a>>,
    surface: &'a Surface,
}

impl<'a, 'de> de::EnumAccess<'de> for EnumReader<'a> {
    type Error = ValueError;
    type Variant = PayloadReader<'a>;

    fn variant_seed<V: DeserializeSeed<'de>>(
        self,
        seed: V,
    ) -> Result<(V::Value, PayloadReader<'a>), ValueError> {
        let variant = seed.deserialize(self.variant.into_deserializer())?;
        Ok((
            variant,
            PayloadReader {
                payload: self.payload,
                surface: self.surface,
            },
        ))
    }
}

struct PayloadReader<'a> {
    payload: Option<Payload<'a>>,
    surface: &'a Surface,
}

impl<'a> PayloadReader<'a> {
    fn call(self) -> Result<Payload<'a>, ValueError> {
        self.payload
            .ok_or_else(|| ValueError("expected a call".to_owned()))
    }
}

impl<'de> de::VariantAccess<'de> for PayloadReader<'_> {
    type Error = ValueError;

    fn unit_variant(self) -> Result<(), ValueError> {
        match self.payload {
            Some(payload) if !payload.args.is_empty() => {
                Err(ValueError(format!("`{}` takes no arguments", payload.call)))
            }
            _ => Ok(()),
        }
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(
        self,
        seed: T,
    ) -> Result<T::Value, ValueError> {
        let surface = self.surface;
        seed.deserialize(PayloadDeserializer {
            payload: self.call()?,
            surface,
        })
    }

    fn tuple_variant<V: Visitor<'de>>(self, _: usize, visitor: V) -> Result<V::Value, ValueError> {
        let surface = self.surface;
        let payload = self.call()?;
        if payload.args.iter().any(|arg| arg.name.is_some()) {
            return Err(ValueError(format!(
                "`{}` takes positional arguments",
                payload.call
            )));
        }
        visitor.visit_seq(SeqReader {
            items: payload.args.iter().map(|arg| arg.value.as_ref()),
            index: 0,
            surface,
        })
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, ValueError> {
        let surface = self.surface;
        let record = self.call()?.record(fields)?;
        read_struct(borrowed(&record), None, fields, surface, visitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    enum Action {
        Outcome(Outcome),
        SetAILeash { meters: f32 },
        Amount(u32),
        Pair(i32, String),
        Cue(Cue),
        Halt,
    }

    #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    struct Outcome {
        kind: Kind,
        message: Option<String>,
        at: (f32, f32, f32),
        turn: (f32, f32, f32, f32),
        tags: std::collections::BTreeMap<String, u8>,
    }

    #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    struct Cue {
        message: String,
        speaker: String,
        hull: String,
        dwell: f32,
    }

    #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    enum Kind {
        Victory,
        Defeat,
    }

    const SURFACE: &Surface = &Surface {
        variants: &[VariantSurface {
            enum_name: "Action",
            variant: "Cue",
            renames: &[("message", "text")],
            default_texts: &[("speaker", "")],
            words: &[("hull", "ship", "spaceship")],
            durations: &["dwell"],
        }],
        structs: &[],
    };

    fn named(name: &str, value: CallArgValue) -> CallArg {
        CallArg {
            name: Some(name.to_owned()),
            value,
        }
    }

    #[test]
    fn a_variant_name_is_written_in_snake_case() {
        assert_eq!(snake_case("SetAILeash"), "set_ai_leash");
        assert_eq!(snake_case("SpawnScenarioObject"), "spawn_scenario_object");
        assert_eq!(snake_case("KeyW"), "key_w");
        assert_eq!(snake_case("Digit1"), "digit1");
        assert_eq!(snake_case("HUDReadout"), "hud_readout");
    }

    #[test]
    fn every_value_shape_reads_back_as_written() {
        let actions = vec![
            Action::Outcome(Outcome {
                kind: Kind::Defeat,
                message: None,
                at: (1.0, -2.5, 0.1),
                turn: (0.0, 0.0, 0.0, 1.0),
                tags: [("hull plate".to_owned(), 3)].into_iter().collect(),
            }),
            Action::SetAILeash { meters: 1500.0 },
            Action::Amount(7),
            Action::Pair(-3, "x".to_owned()),
            Action::Halt,
        ];

        let written = to_value(&actions, &Surface::SERDE).unwrap();
        let read: Vec<Action> = from_value(&written, &Surface::SERDE).unwrap();

        assert_eq!(read, actions);
        let CallArgValue::List(items) = &written else {
            panic!("{written:?}")
        };
        let CallArgValue::Call(outcome) = &items[0] else {
            panic!("{items:?}")
        };
        assert_eq!(outcome.name, "outcome");
        assert_eq!(outcome.args[0].name.as_deref(), Some("kind"));
        assert_eq!(
            outcome.args[0].value,
            CallArgValue::Ident("defeat".to_owned())
        );
        assert_eq!(items[4], CallArgValue::Ident("halt".to_owned()));
    }

    /// A surface spells a variant its own way at any depth: renamed fields,
    /// a left-out default, a word for a string and a duration, both ways.
    #[test]
    fn a_surface_spells_its_variant_both_ways_at_any_depth() {
        let cue = Cue {
            message: "Cut.".to_owned(),
            speaker: String::new(),
            hull: "spaceship".to_owned(),
            dwell: 4.0,
        };
        let actions = vec![Action::Cue(cue)];

        let written = to_value(&actions, SURFACE).unwrap();

        let CallArgValue::List(items) = &written else {
            panic!("{written:?}")
        };
        let CallArgValue::Call(call) = &items[0] else {
            panic!("{items:?}")
        };
        assert_eq!(
            call.args,
            vec![
                named("text", CallArgValue::Str("Cut.".to_owned())),
                named("hull", CallArgValue::Ident("ship".to_owned())),
                named("dwell", CallArgValue::DurationSecs(4.0)),
            ]
        );
        let read: Vec<Action> = from_value(&written, SURFACE).unwrap();
        assert_eq!(read, actions);
    }

    /// The written `.nova` text, not only the value, carries every shape:
    /// a scenario formatted and parsed back reads to the same Rust values,
    /// handler label and canvas point included.
    #[test]
    fn a_bridged_scenario_reads_back_from_its_formatted_text() {
        use crate::{
            ast::{Decl, EventHandler, NovaFile, ScenarioDecl, SlashId},
            format::format_nova,
            parser::parse_nova,
        };
        let long = "a message long enough that the formatter breaks the action over lines";
        let actions = vec![
            Action::Outcome(Outcome {
                kind: Kind::Victory,
                message: Some(long.to_owned()),
                at: (1.0, -2.5, 0.1),
                turn: (0.0, 0.70710677, 0.0, 0.70710677),
                tags: [("hull plate".to_owned(), 3), ("bridge".to_owned(), 1)]
                    .into_iter()
                    .collect(),
            }),
            Action::SetAILeash { meters: 1500.0 },
            Action::Pair(-3, "x".to_owned()),
            Action::Halt,
        ];
        let calls = actions
            .iter()
            .map(|action| to_variant_call(action, &Surface::SERDE).unwrap())
            .collect();
        let file = NovaFile {
            mod_header: None,
            decls: vec![Decl::Scenario(ScenarioDecl {
                id: SlashId::new("test/run"),
                name: "Run".to_owned(),
                description: "A run.".to_owned(),
                role: "chapter".to_owned(),
                cubemap: "sky.png".to_owned(),
                world: call("void", Vec::new()),
                skybox_brightness: Some(2.5),
                music: None,
                thumbnail: None,
                keys: Some(vec!["FREE LOOK".to_owned(), "STOP".to_owned()]),
                watches: vec![to_value(&Kind::Defeat, &Surface::SERDE).unwrap()],
                handlers: vec![EventHandler {
                    event: "OnStart".to_owned(),
                    once: Some(SlashId::new("open")),
                    label: Some("open".to_owned()),
                    at: Some([120.0, -40.5]),
                    filters: Vec::new(),
                    actions: calls,
                    span: Span::default(),
                }],
                span: Span::default(),
            })],
        };

        let text = format_nova(&file);
        let parsed = parse_nova(&text).unwrap_or_else(|error| panic!("{error:?}\n{text}"));

        let Decl::Scenario(scenario) = &parsed.decls[0] else {
            panic!("{parsed:?}")
        };
        let handler = &scenario.handlers[0];
        assert_eq!(
            (handler.label.as_deref(), handler.at),
            (Some("open"), Some([120.0, -40.5]))
        );
        assert_eq!(scenario.skybox_brightness, Some(2.5));
        assert_eq!(
            scenario.keys,
            Some(vec!["FREE LOOK".to_owned(), "STOP".to_owned()])
        );
        let read: Vec<Action> = handler
            .actions
            .iter()
            .map(|call| from_value(&CallArgValue::Call(call.clone()), &Surface::SERDE).unwrap())
            .collect();
        assert_eq!(read, actions, "{text}");
        assert!(
            text.contains("outcome(\n"),
            "the long action breaks:\n{text}"
        );
    }

    #[test]
    fn leading_positional_arguments_fill_the_first_fields_in_order() {
        let positional = |value| CallArg { name: None, value };
        let cue = CallArgValue::Call(call(
            "cue",
            vec![
                positional(CallArgValue::Str("Hold.".to_owned())),
                named("hull", CallArgValue::Ident("ship".to_owned())),
                named("dwell", CallArgValue::DurationSecs(2.0)),
            ],
        ));
        let leash =
            CallArgValue::Call(call("set_ai_leash", vec![positional(CallArgValue::Int(5))]));
        let twice = CallArgValue::Call(call(
            "cue",
            vec![
                positional(CallArgValue::Str("Hold.".to_owned())),
                named("text", CallArgValue::Str("Again.".to_owned())),
            ],
        ));
        let late = CallArgValue::Call(call(
            "set_ai_leash",
            vec![
                named("meters", CallArgValue::Int(5)),
                positional(CallArgValue::Int(6)),
            ],
        ));

        assert_eq!(
            from_value::<Action>(&cue, SURFACE).unwrap(),
            Action::Cue(Cue {
                message: "Hold.".to_owned(),
                speaker: String::new(),
                hull: "spaceship".to_owned(),
                dwell: 2.0,
            })
        );
        assert_eq!(
            from_value::<Action>(&leash, &Surface::SERDE).unwrap(),
            Action::SetAILeash { meters: 5.0 }
        );
        let twice = from_value::<Action>(&twice, SURFACE).unwrap_err();
        assert!(twice.0.contains("`message` is given twice"), "{twice}");
        let late = from_value::<Action>(&late, &Surface::SERDE).unwrap_err();
        assert!(
            late.0.contains("a positional argument after a named one"),
            "{late}"
        );
    }

    #[test]
    fn a_value_that_does_not_fit_names_its_path() {
        let bad_kind = CallArgValue::Call(call(
            "outcome",
            vec![named("kind", CallArgValue::Ident("draw".to_owned()))],
        ));
        let typo = CallArgValue::Call(call(
            "set_ai_leash",
            vec![named("meter", CallArgValue::Int(5))],
        ));

        let kind = from_value::<Action>(&bad_kind, &Surface::SERDE).unwrap_err();
        let field = from_value::<Action>(&typo, &Surface::SERDE).unwrap_err();

        assert!(
            kind.0
                .starts_with("outcome: kind: unknown `Kind` variant `draw`"),
            "{kind}"
        );
        assert!(
            field.0.starts_with("set_ai_leash: unknown field `meter`"),
            "{field}"
        );
    }
}
