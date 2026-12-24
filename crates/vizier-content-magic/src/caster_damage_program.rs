//! A fixed damage proposal addressed to the player captured at cast time.

use vizier_rules::{Operation, ProgramKind, ProposalKind, ValueType};

use crate::{
    AbilityDefinition, AbilityKind, DefinitionCatalog, TriggerCapture, TriggerEventKind,
    TriggerObservationCondition, TriggerSubject,
};

pub(crate) fn amount(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> Option<i64> {
    let trigger = ability.trigger.as_ref()?;
    if ability.kind != AbilityKind::Triggered
        || !crate::ability_contract::unstaged_metadata(ability)
        || !ability.targets.is_empty()
        || !ability.programs.continuous.is_empty()
        || trigger.event != TriggerEventKind::SpellCast
        || trigger.subject != TriggerSubject::Any
        || !matches!(
            trigger.from_zone,
            None | Some(crate::AbilityZone::Graveyard)
        )
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.captures != [TriggerCapture::SpellCaster]
        || !matches!(
            trigger.observation_condition,
            None | Some(
                TriggerObservationCondition::SpellManaValueAtMost(_)
                    | TriggerObservationCondition::SpellManaValueAtLeast(_)
                    | TriggerObservationCondition::SpellCardProperty(_)
                    | TriggerObservationCondition::QualifiedSpellCastOrdinal { .. }
            )
        )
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
        && out.value_type == ValueType::Int
        && *value > 0
        && inputs.as_slice() == [*player, *out])
    .then_some(*value)
}
