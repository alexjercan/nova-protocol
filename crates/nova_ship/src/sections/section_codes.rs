//! Held Hull pane section codes. The interface assigns them; the save checkpoints them.

use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};

use bevy::prelude::*;
use nova_gameplay::prelude::SectionClass;

use super::design_sections::ShipDesignSections;

/// The badge prefix used for a section's class.
pub fn code_prefix(kind: SectionClass) -> &'static str {
    match kind {
        SectionClass::Hull => "HULL",
        SectionClass::Thruster => "THR",
        SectionClass::Controller => "CTL",
        SectionClass::Turret => "PDC",
        SectionClass::Torpedo => "TRB",
        SectionClass::Railgun => "RAIL",
        SectionClass::Docking => "DOCK",
        SectionClass::CargoIntake => "CGO",
        SectionClass::Mining => "MNG",
    }
}

/// Codes for the sections of a hull's design, live or lost, keyed by design id.
/// The root holds them after the player leaves it. Child labels are derived.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct ShipSectionCodes(BTreeMap<String, String>);

impl ShipSectionCodes {
    /// Keep surviving codes and give each new section the lowest free index
    /// of its class, in design id order.
    pub fn of<'a>(held: Option<&'a Self>, design: &ShipDesignSections) -> Cow<'a, Self> {
        if let Some(held) = held.filter(|held| held.covers(design)) {
            return Cow::Borrowed(held);
        }
        let classes: BTreeMap<_, _> = design
            .0
            .iter()
            .map(|section| (section.id.as_str(), section.config.kind.class()))
            .collect();
        let mut codes = held.cloned().unwrap_or_default();
        codes.0.retain(|id, _| classes.contains_key(id.as_str()));
        let taken: BTreeSet<_> = codes.0.values().cloned().collect();
        let mut next = BTreeMap::new();
        for (id, class) in classes {
            if !codes.0.contains_key(id) {
                let prefix = code_prefix(class);
                let code = free_code(&taken, prefix, next.entry(prefix).or_insert(1));
                codes.0.insert(id.to_string(), code);
            }
        }
        Cow::Owned(codes)
    }

    fn covers(&self, design: &ShipDesignSections) -> bool {
        self.0.len() == design.0.len()
            && design
                .0
                .iter()
                .all(|section| self.0.contains_key(&section.id))
    }

    /// The code held by the design section, if assigned.
    pub fn get(&self, id: &str) -> Option<&str> {
        self.0.get(id).map(String::as_str)
    }

    /// The code of `class` with the lowest free index.
    pub fn free(&self, class: SectionClass) -> String {
        free_code(
            &self.0.values().cloned().collect(),
            code_prefix(class),
            &mut 1,
        )
    }

    /// Write the assigned indices in section id order, without recoding.
    ///
    /// # Errors
    /// The held map does not exactly cover `design` with canonical codes.
    pub fn checkpoint(&self, design: &ShipDesignSections) -> Result<Vec<(String, u32)>, String> {
        if !self.covers(design) {
            return Err("held codes do not cover the current design".to_string());
        }
        let mut indices = Vec::with_capacity(self.0.len());
        for (id, code) in &self.0 {
            let class = design
                .get(id)
                .expect("coverage checked")
                .config
                .kind
                .class();
            let index = code
                .rsplit_once('-')
                .and_then(|(_, tail)| tail.parse::<u32>().ok())
                .filter(|&index| *code == format!("{}-{index}", code_prefix(class)))
                .ok_or_else(|| format!("section '{id}' has noncanonical code '{code}'"))?;
            indices.push((id.clone(), index));
        }
        Self::from_checkpoint(
            design
                .0
                .iter()
                .map(|section| (section.id.as_str(), section.config.kind.class())),
            &indices,
        )?;
        Ok(indices)
    }

    /// Restore a complete held map against the effective design, without
    /// inferring indices from order or requiring the sections to be live.
    ///
    /// # Errors
    /// An id is unknown, repeated or omitted, an index is zero, or a class
    /// repeats an index. Gaps and index reuse across classes are valid.
    pub fn from_checkpoint<'a>(
        design: impl IntoIterator<Item = (&'a str, SectionClass)>,
        indices: &[(String, u32)],
    ) -> Result<Self, String> {
        let mut remaining = BTreeMap::new();
        for (id, class) in design {
            if remaining.insert(id, class).is_some() {
                return Err(format!("the design repeats section '{id}'"));
            }
        }
        let mut codes = BTreeMap::new();
        let mut taken = BTreeSet::new();
        for (id, index) in indices {
            let class = remaining
                .remove(id.as_str())
                .ok_or_else(|| format!("unknown or repeated section '{id}'"))?;
            let code = format!("{}-{index}", code_prefix(class));
            if *index == 0 || !taken.insert(code.clone()) {
                return Err(format!("section '{id}' has zero or repeated code '{code}'"));
            }
            codes.insert(id.clone(), code);
        }
        if let Some((id, _)) = remaining.first_key_value() {
            return Err(format!("section '{id}' has no held code"));
        }
        Ok(Self(codes))
    }
}

fn free_code(taken: &BTreeSet<String>, prefix: &str, next: &mut u32) -> String {
    loop {
        let code = format!("{prefix}-{next}");
        *next += 1;
        if !taken.contains(&code) {
            return code;
        }
    }
}
