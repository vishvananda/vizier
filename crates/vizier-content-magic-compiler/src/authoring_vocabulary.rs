//! Adapter-owned guided choices pinned to an admitted base and its rules vocabulary.
use crate::{CompiledCard, DefinitionCatalog};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize)]
pub struct AuthoringChoice {
    pub value: String,
    pub supported: bool,
    pub unavailable_reason: Option<&'static str>,
}
#[derive(Debug, Clone, Serialize)]
pub struct AuthoringSubtype {
    pub choice: AuthoringChoice,
    pub card_types: Vec<String>,
}
#[derive(Debug, Clone, Serialize)]
pub struct AuthoringManaChoice {
    pub choice: AuthoringChoice,
    pub family: &'static str,
}
#[derive(Debug, Clone, Serialize)]
pub struct AuthoringVocabulary {
    pub schema: u32,
    pub game: &'static str,
    /// Array order is the adapter's canonical display order.
    pub supertypes: Vec<AuthoringChoice>,
    pub card_types: Vec<AuthoringChoice>,
    pub subtypes: Vec<AuthoringSubtype>,
    pub mana: Vec<AuthoringManaChoice>,
    pub generic_maximum: u32,
    pub cost_byte_limit: usize,
}
fn choice(value: &str, reason: Option<&'static str>) -> AuthoringChoice {
    AuthoringChoice {
        value: value.into(),
        supported: reason.is_none(),
        unavailable_reason: reason,
    }
}

/// Lists admitted base types, pinned creature subtypes and unambiguous subtype
/// families. Availability is a field-level constraint, not validation of a new
/// combination or its rules. Every authored definition still needs admission.
#[must_use]
pub fn authoring_vocabulary(cards: &[CompiledCard]) -> AuthoringVocabulary {
    vocabulary(cards.iter().flat_map(|card| &card.card.faces).map(|face| {
        (
            face.type_line.supertypes.clone(),
            face.type_line.card_types.clone(),
            face.type_line.subtypes.clone(),
        )
    }))
}

/// Lists guided choices from the printed faces in an admitted base catalog.
#[must_use]
pub fn authoring_vocabulary_from_catalog(
    catalog: &DefinitionCatalog,
) -> Option<AuthoringVocabulary> {
    let registries = &catalog.registries;
    let lines = catalog
        .cards
        .iter()
        .flat_map(|card| card.faces.iter())
        .map(|face| {
            let line = &catalog.face(*face)?.type_line;
            Some((
                line.supertypes
                    .iter()
                    .map(|id| {
                        registries
                            .supertypes
                            .get(*id)
                            .map(|entry| entry.external_id.clone())
                    })
                    .collect::<Option<Vec<_>>>()?,
                line.card_types
                    .iter()
                    .map(|id| {
                        registries
                            .card_types
                            .get(*id)
                            .map(|entry| entry.external_id.clone())
                    })
                    .collect::<Option<Vec<_>>>()?,
                line.subtypes
                    .iter()
                    .map(|id| {
                        registries
                            .subtypes
                            .get(*id)
                            .map(|entry| entry.external_id.clone())
                    })
                    .collect::<Option<Vec<_>>>()?,
            ))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(vocabulary(lines))
}

type TypeNames = (Vec<String>, Vec<String>, Vec<String>);

fn vocabulary(lines: impl IntoIterator<Item = TypeNames>) -> AuthoringVocabulary {
    let mut types = BTreeSet::new();
    let mut supers = BTreeSet::new();
    let mut subtypes = BTreeMap::<String, Vec<BTreeSet<String>>>::new();
    for (supertypes, card_types, names) in lines {
        types.extend(card_types.iter().cloned());
        supers.extend(supertypes);
        for subtype in names {
            subtypes
                .entry(subtype)
                .or_default()
                .push(card_types.iter().cloned().collect());
        }
    }
    let creature = crate::CREATURE_SUBTYPES.lines().collect::<BTreeSet<_>>();
    for subtype in &creature {
        subtypes.entry((*subtype).into()).or_default();
    }
    let subtypes = subtypes
        .into_iter()
        .map(|(name, owners)| {
            let families = if creature.contains(name.as_str()) {
                BTreeSet::from(["Creature".into(), "Kindred".into()])
            } else {
                subtype_family(&owners)
            };
            let reason = if name.contains(char::is_whitespace) {
                Some("multiword_subtype_source_unavailable")
            } else if families.is_empty() {
                Some("ambiguous_subtype_family")
            } else {
                None
            };
            AuthoringSubtype {
                choice: choice(&name, reason),
                card_types: families.into_iter().collect(),
            }
        })
        .collect();
    let observed_choice = |name: &str, observed: &BTreeSet<String>| {
        choice(
            name,
            (!observed.contains(name)).then_some("not_admitted_in_base"),
        )
    };
    AuthoringVocabulary {
        schema: 1,
        game: "mtg",
        supertypes: ["Basic", "Legendary", "Ongoing", "Snow", "World"]
            .into_iter()
            .map(|name| observed_choice(name, &supers))
            .collect(),
        card_types: [
            "Kindred",
            "Artifact",
            "Enchantment",
            "Land",
            "Creature",
            "Planeswalker",
            "Battle",
            "Instant",
            "Sorcery",
        ]
        .into_iter()
        .map(|name| observed_choice(name, &types))
        .collect(),
        subtypes,
        mana: mana_choices(),
        generic_maximum: u32::MAX,
        cost_byte_limit: crate::MAX_AUTHORING_COST_BYTES,
    }
}

fn subtype_family(owners: &[BTreeSet<String>]) -> BTreeSet<String> {
    let families = owners
        .iter()
        .map(|owner| {
            owner
                .iter()
                .filter(|name| !matches!(name.as_str(), "Creature" | "Kindred"))
                .cloned()
                .collect::<BTreeSet<_>>()
        })
        .collect::<Vec<_>>();
    let Some(first) = families.first() else {
        return BTreeSet::new();
    };
    let shared = families.iter().skip(1).fold(first.clone(), |shared, next| {
        shared.intersection(next).cloned().collect()
    });
    if shared.len() == 1 {
        return shared;
    }
    let union = families.into_iter().flatten().collect::<BTreeSet<_>>();
    if !union.is_empty()
        && union
            .iter()
            .all(|name| matches!(name.as_str(), "Instant" | "Sorcery"))
    {
        return BTreeSet::from(["Instant".into(), "Sorcery".into()]);
    }
    BTreeSet::new()
}
fn mana_choices() -> Vec<AuthoringManaChoice> {
    let mut candidates = vec![];
    for symbol in ["W", "U", "B", "R", "G", "C"] {
        candidates.push((symbol.to_owned(), "ordinary"));
    }
    for (symbol, family) in [
        ("X", "variable"),
        ("Y", "variable"),
        ("Z", "variable"),
        ("S", "snow"),
    ] {
        candidates.push((symbol.to_owned(), family));
    }
    for color in ["W", "U", "B", "R", "G"] {
        candidates.push((format!("{color}/P"), "phyrexian"));
        candidates.push((format!("2/{color}"), "generic_hybrid"));
    }
    for pair in [
        "W/U", "U/B", "B/R", "R/G", "G/W", "W/B", "U/R", "B/G", "R/W", "G/U",
    ] {
        candidates.push((pair.to_owned(), "hybrid"));
        candidates.push((format!("{pair}/P"), "hybrid_phyrexian"));
    }
    candidates
        .into_iter()
        .map(|(symbol, family)| AuthoringManaChoice {
            choice: choice(
                &symbol,
                crate::catalog_builder::parse_mana_symbol(&symbol)
                    .is_err()
                    .then_some("unsupported_mana_symbol"),
            ),
            family,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn card(line: &str) -> CompiledCard {
        let text = if line.starts_with("Instant") || line.starts_with("Sorcery") {
            "Draw a card."
        } else if line.starts_with("Artifact") && !line.contains("Creature") {
            "{T}: Add {C}."
        } else {
            ""
        };
        let source = serde_json::from_value(serde_json::json!({"name":"Notebook", "layout":"normal",
            "oracle_id":"00000000-0000-4000-8000-000000000001", "type_line":line,"mana_cost":"{1}","power":"1","toughness":"1","oracle_text":text})).unwrap();
        crate::CardCompilerInput::Oracle(source)
            .compile(&crate::default_ruleset().unwrap())
            .unwrap()
    }
    #[test]
    fn separates_creature_families_and_derives_noncreature_subtypes_from_the_base() {
        let vocabulary = authoring_vocabulary(&[
            card("Artifact Creature — Golem Vehicle"),
            card("Artifact — Vehicle"),
            card("Land Creature — Forest Dryad"),
            card("Basic Land — Forest"),
            card("Instant — Arcane"),
            card("Sorcery — Arcane"),
        ]);
        let family = |name| {
            &vocabulary
                .subtypes
                .iter()
                .find(|s| s.choice.value == name)
                .unwrap()
                .card_types
        };
        assert_eq!(family("Golem"), &["Creature", "Kindred"]);
        assert_eq!(family("Forest"), &["Land"]);
        assert_eq!(family("Vehicle"), &["Artifact"]);
        assert_eq!(family("Arcane"), &["Instant", "Sorcery"]);
        assert!(
            !vocabulary
                .card_types
                .iter()
                .find(|s| s.value == "Planeswalker")
                .unwrap()
                .supported
        );
        assert!(
            vocabulary
                .supertypes
                .iter()
                .find(|s| s.value == "Basic")
                .unwrap()
                .supported
        );
    }
    #[test]
    fn palette_availability_matches_the_typed_cost_parser() {
        for symbol in mana_choices() {
            assert_eq!(
                crate::parse_authoring_mana_cost(Some(&format!("{{{}}}", symbol.choice.value)))
                    .is_ok(),
                symbol.choice.supported
            );
            assert_eq!(
                symbol.choice.supported,
                symbol.choice.unavailable_reason.is_none()
            );
        }
    }
}
