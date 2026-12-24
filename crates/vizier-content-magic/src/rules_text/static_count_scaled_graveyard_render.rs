use super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    CharacteristicCount, DefinitionCatalog, StaticObjectRelation, StaticSelectorDefinition,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    count: CharacteristicCount,
    subject_count: bool,
    power: i64,
    toughness: i64,
    selector: Option<&StaticSelectorDefinition>,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if count != CharacteristicCount::SourceControllerGraveyardCards {
        return Ok(None);
    }
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("attached graveyard-count power modifier");
    let selected = selector.ok_or_else(invalid)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    let expected = StaticSelectorDefinition {
        permanent_types: vec![creature],
        type_match: crate::StaticTypeMatch::Any,
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: crate::StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        object_filter: None,
        attacking: false,
        blocking: false,
        object_relation: StaticObjectRelation::AttachedToSource,
        predicate: None,
    };
    if subject_count || power != -1 || toughness != 0 || selected != &expected {
        return Err(invalid());
    }
    Ok(Some(vec![RulesTextToken::Text(
        "Enchanted creature gets -X/-0, where X is the number of cards in your graveyard."
            .to_owned(),
    )]))
}
