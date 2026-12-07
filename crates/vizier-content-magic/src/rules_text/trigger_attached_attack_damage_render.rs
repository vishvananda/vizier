use vizier_rules::{
    CaptureKind, CaptureSpec, DAMAGE_SOURCE_CAPTURE, Operation, ProposalKind, ValueType,
};

use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, DefinitionCatalog, NumberExpr, TargetChooser,
    TargetPredicate, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

use super::super::super::decode::ProgramDecoder;
use super::super::super::fragments::{TokenBuilder, attached_subject, number};
use super::super::super::token::{NumberStyle, RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(invalid("enchanted creature attack trigger"))?;
    if trigger.event != TriggerEventKind::AttackersDeclared
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.object_filter.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        return Err(invalid("enchanted creature attack trigger axes"));
    }
    let [target] = ability.targets.as_slice() else {
        return Err(invalid("one any-target group"));
    };
    if target.maximum_source_counter.is_some()
        || target.minimum != 1
        || target.maximum != 1
        || target.predicate != TargetPredicate::Any
        || !target.distinct
        || target.chooser != TargetChooser::AbilityController
    {
        return Err(invalid("one any-target group"));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(invalid("enchanted creature attack resolution"))?;
    let [subject, target_parameter] = program.parameters.as_slice() else {
        return Err(invalid("captured attacker and chosen target"));
    };
    if program.kind != vizier_rules::ProgramKind::TriggerResolution
        || subject.value_type != ValueType::Object
        || target_parameter.value_type != ValueType::Target
        || program.captures
            != [CaptureSpec {
                tag: DAMAGE_SOURCE_CAPTURE,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            }]
        || !matches!(program.operations.as_slice(), [
            Operation::Capture { capture_tag: DAMAGE_SOURCE_CAPTURE, value },
            Operation::ValidateTarget { target, target_spec: 1 },
            Operation::ConstInt { out: amount, .. },
            Operation::ProposeEvent { kind: ProposalKind::Damage, inputs },
            Operation::Return,
        ] if value == subject && target == target_parameter && inputs == &[*target, *amount])
    {
        return Err(invalid("captured attacker deals the damage"));
    }
    let decoder = ProgramDecoder::new(program)?;
    let [target_register, amount_register] = decoder.proposal(ProposalKind::Damage)? else {
        return Err(invalid("one attack damage proposal"));
    };
    decoder.require_validated_target(*target_register)?;
    let NumberExpr::Constant(amount) = decoder.number(*amount_register)? else {
        return Err(invalid("fixed attack damage amount"));
    };
    if amount <= 0 {
        return Err(invalid("positive attack damage amount"));
    }

    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(attached_subject(catalog, face, false)?);
    output.text(" attacks, it deals ");
    output.token(number(amount, NumberStyle::Digits));
    output.text(" damage to any target.");
    Ok(output.finish())
}

fn invalid(shape: &'static str) -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(shape)
}
