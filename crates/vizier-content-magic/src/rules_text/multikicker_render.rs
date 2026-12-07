//! Decode the captured payment-count life effect without consulting Oracle text.
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, TriggerCapture,
    TriggerEventKind, TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, ValueType};

pub(super) fn entry_life(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("multikicker entry life");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.intervening_condition.is_some()
        || trigger.captures != [TriggerCapture::TimesKicked]
        || !ability.targets.is_empty()
        || program.kind != ProgramKind::TriggerResolution
    {
        return Err(invalid());
    }
    let [player, count] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ConstInt { out: factor, value },
        Operation::CheckedMultiply {
            out: amount,
            left,
            right,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if player.value_type != ValueType::Player
        || count.value_type != ValueType::Int
        || *left != *count
        || right != factor
        || inputs != &[*player, *amount]
        || *value <= 0
        || *value > i64::from(u16::MAX)
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(format!(
        "When this creature enters, you gain {value} life for each time it was kicked."
    ))])
}
