//! Validate the return program, its death capture and its granted upkeep ability.
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, DefinitionCatalog, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached death Aura reincarnation");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = catalog
        .program(ability.programs.resolution.ok_or_else(invalid)?)
        .ok_or_else(invalid)?;
    let ordinal = crate::aura_reincarnation::decode(program).ok_or_else(invalid)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.to_zone != Some(crate::AbilityZone::Graveyard)
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.object_filter != Some(crate::TargetPredicate::PermanentTypes(vec![creature]))
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.captures != [crate::TriggerCapture::ZoneChangePredecessor]
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.exclude_source
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let granted = catalog
        .ability(
            catalog
                .ability_on_owner(ability.owner, ordinal)
                .ok_or_else(invalid)?,
        )
        .ok_or_else(invalid)?;
    let damage = upkeep_damage(catalog, granted).ok_or_else(invalid)?;
    Ok(vec![RulesTextToken::Text(format!(
        "When enchanted creature dies, that creature's controller chooses a creature that this card could enchant. If the player does, return this card to the battlefield under your control attached to that creature. If they don't, return this card to the battlefield under your control as a non-Aura enchantment. It loses \"enchant creature\" and gains \"At the beginning of that player's upkeep, this enchantment deals {damage} damage to that player.\""
    ))])
}

fn upkeep_damage(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> Option<i64> {
    let trigger = ability.trigger.as_ref()?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(crate::TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::ChosenPlayer
        || !trigger.captures.is_empty()
        || trigger.subject != TriggerSubject::Any
        || !ability.targets.is_empty()
    {
        return None;
    }
    let program = catalog.program(ability.programs.resolution?)?;
    let [player] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstInt { out, value },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && player.value_type == ValueType::Player
        && *value > 0
        && inputs.as_slice() == [*player, *out])
    .then_some(*value)
}
