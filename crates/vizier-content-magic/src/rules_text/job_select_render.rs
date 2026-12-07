//! Source-blind recognition of the fixed Job select trigger and Hero definition.
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, ProgramKind, Register, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("job select typed contract");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [definition] = ability.token_definitions.as_slice() else {
        return Err(invalid());
    };
    let hero = catalog.token(*definition).ok_or_else(invalid)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    let subtype = catalog
        .registries
        .subtypes
        .id_for("Hero")
        .ok_or_else(invalid)?;
    let definition = Register::new(0, ValueType::Definition);
    let controller = Register::new(1, ValueType::Player);
    if ability.kind != AbilityKind::Triggered
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.from_zone.is_some()
        || trigger.step.is_some()
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || !trigger.additional_events.is_empty()
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
        || trigger.observation_condition.is_some()
        || !ability.targets.is_empty()
        || program.kind != ProgramKind::TriggerResolution
        || program.parameters != [definition, controller]
        || program.operations
            != [
                Operation::ApplyAction {
                    kind: ActionKind::JobSelect,
                    inputs: vec![definition, controller],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ]
        || hero.type_line.card_types != [creature]
        || hero.type_line.subtypes != [subtype]
        || !hero.type_line.supertypes.is_empty()
        || hero.colors != crate::ColorSet::default()
        || hero.power != Some(crate::NumberExpr::Constant(1))
        || hero.toughness != Some(crate::NumberExpr::Constant(1))
        || !hero.abilities.is_empty()
        || !hero.keywords.is_empty()
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text("Job select".to_owned())])
}
