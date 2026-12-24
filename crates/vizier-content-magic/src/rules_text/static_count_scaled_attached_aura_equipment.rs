use super::RulesTextErrorKind;
use super::RulesTextToken;
use crate::{CharacteristicCount, DefinitionCatalog, StaticSelectorDefinition};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    count: CharacteristicCount,
    subject_count: bool,
    power: i64,
    toughness: i64,
    selector: Option<&StaticSelectorDefinition>,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if count != CharacteristicCount::AttachedAurasAndEquipment {
        return Ok(None);
    }
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("attached Aura and Equipment count subject");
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
        object_relation: crate::StaticObjectRelation::AttachedToSource,
        predicate: None,
    };
    if !subject_count || selected != &expected {
        return Err(invalid());
    }
    Ok(Some(vec![RulesTextToken::Text(format!(
        "Enchanted creature gets {power:+}/{toughness:+} for each Aura and Equipment attached to it."
    ))]))
}
