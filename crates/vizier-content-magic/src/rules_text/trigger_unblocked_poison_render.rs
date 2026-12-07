use vizier_rules::{Operation, ProposalKind, ValueType};

use crate::{
    AbilityDefinition, AbilitySource, CounterKind, DefinitionCatalog, TriggerCapture,
    TriggerEventKind, TriggerSubject,
};

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, object_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "unblocked poison trigger",
        ))?;
    if trigger.event != TriggerEventKind::AttackerUnblocked
        || trigger.subject != TriggerSubject::Source
        || trigger.captures.as_slice() != [TriggerCapture::DefendingPlayer]
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.object_filter.is_some()
        || trigger.intervening_condition.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unblocked poison trigger axes",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "unblocked poison program",
        ))?;
    let [player] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "defending player parameter",
        ));
    };
    let [Operation::AsTarget { out: target, input }, ..] = program.operations.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "player counter target",
        ));
    };
    if player.value_type != ValueType::Player
        || target.value_type != ValueType::Target
        || input != player
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "defending player target type",
        ));
    }
    if !program.operations.iter().any(|operation| matches!(operation, Operation::ProposeEvent { kind: ProposalKind::CounterChange, inputs } if inputs.first() == Some(target))) {
        return Err(RulesTextErrorKind::InvalidProgramShape("defending player counter proposal"));
    }
    let change = ProgramDecoder::new(program)?.counter_change()?;
    if change.counter != CounterKind::Poison
        || change.amount != Some(crate::NumberExpr::Constant(1))
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one poison counter",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(object_subject(catalog, face, false));
    output.text(" attacks and isn't blocked, defending player gets a ");
    output.token(RulesTextToken::Counter(CounterKind::Poison));
    output.text(". (A player with ten or more poison counters loses the game.)");
    Ok(output.finish())
}
