//! Shared typed target constructors and printed source evidence helpers.

use crate::{PermanentType, TargetSpecPredicate};

pub(crate) use vizier_content_text::ClauseCursor;

/// Consume a self reference in a printed clause used for evidence.
pub(crate) fn take_source_reference(cursor: &mut ClauseCursor<'_>) -> Option<()> {
    if cursor.take("it") || cursor.take("It") {
        return Some(());
    }
    (cursor.take("this ") || cursor.take("This ")).then_some(())?;
    [
        "enchantment",
        "Equipment",
        "permanent",
        "artifact",
        "creature",
        "land",
        "Aura",
        "token",
    ]
    .into_iter()
    .find_map(|word| cursor.take(word).then_some(()))
}

pub(crate) fn valid_subtype(value: &str) -> bool {
    value.split_whitespace().count() == 1
        && value.starts_with(char::is_uppercase)
        && value.chars().all(char::is_alphabetic)
}

// CR 205.3m from the pinned 2026-08-07 comprehensive rules, retained in
// research/snapshot-manifest.json with SHA-256
// 4381ad1b39ab2c05f7d03633a20f711ed37277074d3266dcba5f38cbb527423f.
// Source target phrases must not register unknown qualifiers as semantic IDs.
pub(crate) fn recognized_creature_subtype(value: &str) -> bool {
    vizier_content_magic::is_creature_subtype(value)
}

pub(crate) fn creature_with_keyword(keyword: crate::GrantedKeyword) -> TargetSpecPredicate {
    creature_characteristics(vec![keyword], crate::TargetSpecControllerRelation::Any)
}

pub(crate) fn creature_characteristics(
    required_keywords: Vec<crate::GrantedKeyword>,
    controller: crate::TargetSpecControllerRelation,
) -> TargetSpecPredicate {
    TargetSpecPredicate::PermanentCharacteristics {
        required_types: vec![PermanentType::Creature],
        required_supertypes: Vec::new(),
        required_subtypes: Vec::new(),
        required_keywords,
        required_colors: Vec::new(),
        excluded_types: Vec::new(),
        excluded_colors: Vec::new(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller,
        owner: crate::TargetSpecOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons: Vec::new(),
    }
}

pub(crate) fn artifact_creature_target() -> TargetSpecPredicate {
    TargetSpecPredicate::PermanentCharacteristics {
        required_types: vec![PermanentType::Artifact, PermanentType::Creature],
        required_supertypes: Vec::new(),
        required_subtypes: Vec::new(),
        required_keywords: Vec::new(),
        required_colors: Vec::new(),
        excluded_types: Vec::new(),
        excluded_colors: Vec::new(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: crate::TargetSpecControllerRelation::Any,
        owner: crate::TargetSpecOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons: Vec::new(),
    }
}

/// The basic land subtype this clause names, if any.
pub(crate) fn basic_land_subtype(value: &str) -> Option<crate::BasicLandType> {
    crate::BasicLandType::ALL
        .into_iter()
        .find(|land_type| land_type.oracle_name() == value)
}
