use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, DurationKind, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    ObjectRelationKind, Operation, ProgramKind, SelectorKind, ValueType,
};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, GrantedKeyword, StaticOperation,
    TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerControllerScope,
    TriggerEventKind, TriggerSubject, decode_static_operation,
};

use super::super::fragments::{TokenBuilder, source_subject};
use super::super::token::{RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "bandmate keyword trigger",
        ))?;
    if trigger.event != TriggerEventKind::AttackersDeclared
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::Source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "bandmate keyword trigger axes",
        ));
    }
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "bandmate keyword resolution",
        ))?;
    let [source, ability_parameter] = resolution.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "bandmate keyword parameters",
        ));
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
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "bandmate keyword resolution shape",
        ));
    }
    let [
        Operation::ConstInt {
            out: relation,
            value: relation_value,
        },
        Operation::Select {
            out: objects,
            selector: SelectorKind::RelatedObjectsOfObject,
            inputs,
            maximum,
        },
        Operation::ForEach {
            collection,
            item,
            maximum: iteration_maximum,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        Operation::Return,
    ] = resolution.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "bandmate keyword resolution operations",
        ));
    };
    if *relation_value != ObjectRelationKind::CombatBandmate.runtime_tag()
        || inputs.as_slice() != [*source, *relation]
        || *maximum != MAXIMUM_BOUNDED_ITEMS
        || *collection != *objects
        || *iteration_maximum != MAXIMUM_BOUNDED_ITEMS
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "bandmate keyword selection",
        ));
    }
    let [
        Operation::AsTarget { out: target, input },
        Operation::ConstInt {
            out: keyword_register,
            value: keyword_value,
        },
        Operation::Capture {
            capture_tag: target_capture,
            value: captured_target,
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
    ] = operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "bandmate keyword iteration",
        ));
    };
    if *input != *item
        || *target_capture != 0
        || *captured_target != *target
        || *keyword_capture != 1
        || *captured_keyword != *keyword_register
        || action_inputs.as_slice() != [*ability_parameter, *duration]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "bandmate keyword continuous effect",
        ));
    }
    let keyword = GrantedKeyword::from_runtime_tag(*keyword_value).ok_or(
        RulesTextErrorKind::InvalidProgramShape("bandmate keyword tag"),
    )?;
    let [contribution_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "bandmate keyword contribution",
        ));
    };
    let contribution =
        catalog
            .program(*contribution_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "bandmate keyword contribution",
            ))?;
    if decode_static_operation(contribution)
        != Ok(StaticOperation::GrantCapturedKeyword {
            target_capture: 0,
            keyword_capture: 1,
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "bandmate keyword contribution shape",
        ));
    }
    let keyword = catalog
        .registries
        .keywords
        .id_for(keyword.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::super::SemanticTokenKind::Keyword,
        ))?;
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(" attacks, all creatures banded with it gain ");
    output.token(RulesTextToken::Keyword(keyword, TermCase::Lowercase));
    output.text(" until end of turn.");
    Ok(output.finish())
}
