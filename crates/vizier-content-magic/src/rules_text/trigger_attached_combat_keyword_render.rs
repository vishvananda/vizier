use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, DurationKind, Operation, ProgramKind, ValueType,
};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, GrantedKeyword, StaticOperation,
    TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerControllerScope,
    TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter, decode_static_operation,
};

use super::super::fragments::{TokenBuilder, attached_subject};
use super::super::token::{RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("attached combat opponent keyword trigger");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::CombatBlock
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::AttachedObject
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || ability.activation.is_some()
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || ability.programs.continuous.len() != 1
    {
        return Err(invalid());
    }

    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [source, ability_parameter] = resolution.parameters.as_slice() else {
        return Err(invalid());
    };
    if resolution.kind != ProgramKind::TriggerResolution
        || source.value_type != ValueType::Object
        || ability_parameter.value_type != ValueType::Ability
        || resolution.captures
            != [
                CaptureSpec {
                    tag: 0,
                    kind: CaptureKind::LockedTarget,
                    value_type: ValueType::Target,
                },
                CaptureSpec {
                    tag: 1,
                    kind: CaptureKind::ChosenValue,
                    value_type: ValueType::Int,
                },
            ]
    {
        return Err(invalid());
    }
    let [
        Operation::AsTarget { out: target, input },
        Operation::Capture {
            capture_tag: target_capture,
            value: captured_target,
        },
        Operation::ConstInt {
            out: keyword_register,
            value: keyword_value,
        },
        Operation::Capture {
            capture_tag: keyword_capture,
            value: captured_keyword,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: action_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = resolution.operations.as_slice()
    else {
        return Err(invalid());
    };
    if *input != *source
        || *target_capture != 0
        || *captured_target != *target
        || *keyword_capture != 1
        || *captured_keyword != *keyword_register
        || action_inputs.as_slice() != [*ability_parameter, *duration]
    {
        return Err(invalid());
    }
    let keyword = GrantedKeyword::from_runtime_tag(*keyword_value).ok_or_else(invalid)?;
    let [contribution_id] = ability.programs.continuous.as_slice() else {
        return Err(invalid());
    };
    let contribution = catalog.program(*contribution_id).ok_or_else(invalid)?;
    if decode_static_operation(contribution)
        != Ok(StaticOperation::GrantCapturedKeyword {
            target_capture: 0,
            keyword_capture: 1,
        })
    {
        return Err(invalid());
    }
    let keyword_id = catalog
        .registries
        .keywords
        .id_for(keyword.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::super::SemanticTokenKind::Keyword,
        ))?;

    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(attached_subject(catalog, face, false)?);
    output.text(" blocks or becomes blocked by a creature, the other creature gains ");
    output.token(RulesTextToken::Keyword(keyword_id, TermCase::Lowercase));
    output.text(" until end of turn.");
    Ok(output.finish())
}
