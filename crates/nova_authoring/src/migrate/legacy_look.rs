//! Offline conversion of the RON hull layout that put the look on the design.

use std::collections::BTreeMap;

use nova_modding::prelude::Content;
use nova_scenario::prelude::ShipVoice;
use proc_macro2::{Delimiter, Group, TokenStream, TokenTree};

#[derive(Default)]
pub(super) struct Looks {
    pub ships: BTreeMap<String, String>,
    pub stations: BTreeMap<String, String>,
    pub notes: Vec<String>,
}

/// RON's parentheses, brackets and literals have the same token boundaries
/// as Rust here. Walk the groups so a comment, string or nested field cannot
/// be mistaken for a hull field. RON still decodes every value after the move.
pub(super) fn read(bytes: &[u8], looks: &mut Looks) -> Result<Vec<Content>, String> {
    let source = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
    let tokens: TokenStream = source
        .parse::<TokenStream>()
        .map_err(|error| error.to_string())?;
    let converted = walk(tokens, looks)?;
    super::legacy_content::read(&converted.to_string()).map_err(|error| error.to_string())
}

/// A RON record split only at commas at its own depth.
struct Record(Vec<Vec<TokenTree>>);

impl Record {
    fn of(group: &Group) -> Self {
        let mut fields = vec![Vec::new()];
        for token in group.stream() {
            if matches!(&token, TokenTree::Punct(p) if p.as_char() == ',') {
                fields.push(Vec::new());
            } else {
                fields.last_mut().unwrap().push(token);
            }
        }
        fields.retain(|field| !field.is_empty());
        Self(fields)
    }

    fn take(&mut self, field: &str) -> Option<Vec<TokenTree>> {
        let index = self.0.iter().position(|tokens| {
            matches!(tokens.as_slice(), [name, TokenTree::Punct(p), ..]
                if is_name(name, field) && p.as_char() == ':')
        })?;
        Some(self.0.remove(index).into_iter().skip(2).collect())
    }

    fn add(&mut self, field: &str, value: impl IntoIterator<Item = TokenTree>) {
        let mut tokens: Vec<_> = format!("{field}:")
            .parse::<TokenStream>()
            .unwrap()
            .into_iter()
            .collect();
        tokens.extend(value);
        self.0.push(tokens);
    }

    fn group(self) -> Group {
        let comma: TokenStream = ",".parse().unwrap();
        Group::new(
            Delimiter::Parenthesis,
            self.0
                .into_iter()
                .flat_map(|field| field.into_iter().chain(comma.clone()))
                .collect(),
        )
    }
}

fn is_name(token: &TokenTree, name: &str) -> bool {
    matches!(token, TokenTree::Ident(id) if id == name)
}

fn ron_value<T: serde::de::DeserializeOwned>(tokens: &[TokenTree]) -> Result<T, String> {
    ron::de::from_str(&tokens.iter().cloned().collect::<TokenStream>().to_string())
        .map_err(|error| error.to_string())
}

/// Split an inline ship hull, or the hull in a station design. Return the
/// style so a spawn can put it next to the design, not inside it.
fn hull(
    group: &Group,
    station: bool,
    looks: &mut Looks,
) -> Result<(Group, Option<String>), String> {
    let mut record = Record::of(group);
    if station {
        let Some(old_hull) = record.take("hull") else {
            return Ok((group.clone(), None));
        };
        let [TokenTree::Group(old_hull)] = old_hull.as_slice() else {
            return Err("expected a station hull record".into());
        };
        let (new_hull, style) = hull(old_hull, false, looks)?;
        record.add("hull", [new_hull.into()]);
        return Ok((record.group(), style));
    }
    let presentation = record.take("presentation");
    if presentation.is_none() {
        if let Some(voice) = record.take("voice") {
            record.add("voice", voice);
            return Ok((record.group(), None));
        }
    }
    let mut voice = match presentation.as_deref() {
        Some([TokenTree::Group(group)]) => Record::of(group),
        Some(_) => return Err("expected a hull presentation record".into()),
        None => Record(Vec::new()),
    };
    let style = match voice.take("style") {
        Some(style) => ron_value::<Option<String>>(&style)?,
        None => None,
    };
    // These are not voice fields. The old editor migration did not carry a
    // hand-authored palette; generated palettes are not read by this tool.
    if let Some(palette) = voice.take("palette") {
        if let Some(palette) = ron_value::<Option<nova_ship::prelude::ShipPaletteConfig>>(&palette)?
        {
            looks.notes.push(format!(
                "hull palette '{}' is dropped; generated spawns take their civilization's palette",
                palette.id,
            ));
        }
    }
    let _ = voice.take("skin");
    let threshold = voice.take("warn_hull_fraction").unwrap_or_else(|| {
        ShipVoice::default()
            .warn_hull_fraction
            .to_string()
            .parse::<TokenStream>()
            .unwrap()
            .into_iter()
            .collect()
    });
    voice.add("warn_hull_fraction", threshold);
    record.add("voice", [voice.group().into()]);
    Ok((record.group(), style))
}

fn walk(tokens: TokenStream, looks: &mut Looks) -> Result<TokenStream, String> {
    let mut converted = TokenStream::new();
    let mut tokens = tokens.into_iter().peekable();
    while let Some(token) = tokens.next() {
        let is_ship = is_name(&token, "Ship");
        let is_spawn = is_name(&token, "Spaceship");
        let is_station = is_name(&token, "Station");
        if let Some(TokenTree::Group(call)) =
            tokens.peek().filter(|_| is_ship || is_spawn || is_station)
        {
            if let [TokenTree::Group(record)] =
                call.stream().into_iter().collect::<Vec<_>>().as_slice()
            {
                if let Some(record) = convert(record, is_ship, is_station, looks)? {
                    converted.extend([
                        token,
                        Group::new(
                            call.delimiter(),
                            TokenStream::from(TokenTree::Group(record)),
                        )
                        .into(),
                    ]);
                    tokens.next();
                    continue;
                }
            }
        }
        if let TokenTree::Group(group) = token {
            converted.extend([TokenTree::Group(Group::new(
                group.delimiter(),
                walk(group.stream(), looks)?,
            ))]);
        } else {
            converted.extend([token]);
        }
    }
    Ok(converted)
}

fn convert(
    group: &Group,
    ship: bool,
    station: bool,
    looks: &mut Looks,
) -> Result<Option<Group>, String> {
    let mut record = Record::of(group);
    let Some(design) = record.take("design") else {
        return Ok(None);
    };
    let (design, style) = match design.as_slice() {
        [TokenTree::Group(blueprint)] if ship || station => {
            let (blueprint, style) = hull(blueprint, station, looks)?;
            if let Some(style) = style {
                let id = record.take("id").ok_or("expected a catalog hull id")?;
                let name = ron_value::<String>(&id)?;
                record.add("id", id);
                (if ship {
                    &mut looks.ships
                } else {
                    &mut looks.stations
                })
                .insert(name, style);
            }
            (vec![blueprint.into()], None)
        }
        [kind, TokenTree::Group(call)] if is_name(kind, "Inline") => {
            let inner: Vec<_> = call.stream().into_iter().collect();
            let [TokenTree::Group(blueprint)] = inner.as_slice() else {
                return Err("expected an inline hull record".into());
            };
            let (blueprint, style) = hull(blueprint, station, looks)?;
            (
                vec![
                    kind.clone(),
                    Group::new(
                        call.delimiter(),
                        TokenStream::from(TokenTree::Group(blueprint)),
                    )
                    .into(),
                ],
                style,
            )
        }
        [kind, TokenTree::Group(call)] if !station && is_name(kind, "Prototype") => {
            let mut source = Record::of(call);
            let style = source
                .take("style")
                .map(|style| ron_value::<Option<String>>(&style))
                .transpose()?
                .flatten();
            (vec![kind.clone(), source.group().into()], style)
        }
        _ => (design, None),
    };
    if let Some(style) = style {
        let explicit = record.take("look");
        let value = match explicit {
            Some(look) => look,
            None => format!("(style: Some({style:?}))")
                .parse::<TokenStream>()
                .unwrap()
                .into_iter()
                .collect(),
        };
        record.add("look", value);
    }
    record.add("design", design);
    Ok(Some(record.group()))
}
