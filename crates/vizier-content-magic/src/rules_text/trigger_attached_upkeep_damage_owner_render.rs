use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr, TriggerControllerScope,
    TriggerEventKind, TriggerStep,
};
use vizier_rules::{
    CaptureKind, DAMAGE_SOURCE_CAPTURE, Operation, ProgramKind, ProposalKind, QueryKind, ValueType,
};

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, attached_target_card_type};
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};
use super::trigger_render::number;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached upkeep owner damage");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != crate::AbilityKind::Triggered
        || ability.activation.is_some()
        || ability.active_zones.zones != [crate::AbilityZone::Battlefield]
        || !super::trigger_attached_damage_token_render::unqualified(trigger)
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != crate::TriggerSubject::Any
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [aura] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let Some(Operation::Query {
        out: source,
        kind: QueryKind::AttachedObject,
        inputs: attached_inputs,
    }) = program.operations.first()
    else {
        return Err(invalid());
    };
    let Some(Operation::Capture {
        capture_tag,
        value: captured_source,
    }) = program.operations.get(1)
    else {
        return Err(invalid());
    };
    let Some(Operation::Query {
        out: owner,
        kind: QueryKind::ObjectOwner,
        inputs: owner_inputs,
    }) = program.operations.get(2)
    else {
        return Err(invalid());
    };
    let Some(Operation::ConstInt { out: amount, .. }) = program.operations.get(3) else {
        return Err(invalid());
    };
    let Some(Operation::ProposeEvent {
        kind: ProposalKind::Damage,
        inputs: damage_inputs,
    }) = program.operations.get(4)
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::TriggerResolution
        || aura.value_type != ValueType::Object
        || source.value_type != ValueType::Object
        || attached_inputs.as_slice() != [*aura]
        || *capture_tag != DAMAGE_SOURCE_CAPTURE
        || *captured_source != *source
        || owner.value_type != ValueType::Player
        || owner_inputs.as_slice() != [*source]
        || amount.value_type != ValueType::Int
        || damage_inputs.as_slice() != [*owner, *amount]
        || program.operations.get(5) != Some(&Operation::Return)
        || program.operations.len() != 6
        || program.captures.as_slice()
            != [vizier_rules::CaptureSpec {
                tag: DAMAGE_SOURCE_CAPTURE,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            }]
    {
        return Err(invalid());
    }
    let amount = ProgramDecoder::new(program)?.integer(*amount)?;
    if amount <= 0 {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, enchanted ");
    output.token(RulesTextToken::CardType(
        attached_target_card_type(catalog, face)?,
        TermCase::Lowercase,
    ));
    output.text(" deals ");
    output.token(number(NumberExpr::Constant(amount)));
    output.text(" damage to its owner.");
    Ok(output.finish())
}
