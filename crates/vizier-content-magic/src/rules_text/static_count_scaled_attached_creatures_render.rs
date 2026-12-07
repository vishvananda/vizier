use crate::{
    CharacteristicCount, DefinitionCatalog, RulesTextToken, StaticObjectRelation, StaticOperation,
    StaticSelectorDefinition,
};

use super::super::super::token::RulesTextErrorKind;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    operation: &StaticOperation,
    selector: Option<&StaticSelectorDefinition>,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let StaticOperation::ModifyPowerToughnessByCount {
        count: CharacteristicCount::SourceControllerCreatures,
        subject_count,
        power,
        toughness,
    } = operation
    else {
        return Ok(None);
    };
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached creature count subject");
    let selected = selector.ok_or_else(invalid)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    let expected = StaticSelectorDefinition {
        permanent_types: vec![creature],
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: crate::StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        with_counter: None,
        attacking: false,
        blocking: false,
        object_relation: StaticObjectRelation::AttachedToSource,
    };
    if *subject_count || selected != &expected {
        return Err(invalid());
    }
    Ok(Some(vec![RulesTextToken::Text(format!(
        "Enchanted creature gets {:+}/{:+} for each creature you control.",
        *power, *toughness
    ))]))
}
