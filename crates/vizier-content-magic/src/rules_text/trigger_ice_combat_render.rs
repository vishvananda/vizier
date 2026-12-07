use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, DecisionKind, ObjectRelationKind, Operation, ProgramKind,
    ScheduleBoundaryKind, ScheduleStep, SelectorKind, ValueType,
};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, RulesTextToken, TargetPredicate,
    TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerControllerScope,
    TriggerEventKind, TriggerStep, TriggerSubject,
};

use super::fragments::{TokenBuilder, ability_activation_prefix, target_phrase};
use super::token::RulesTextErrorKind;

pub(super) fn render_target_unblockable_destroy_target(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_target_unblockable_delayed_destruction(catalog, face, ability, false)
}

pub(super) fn render_target_unblockable_destroy_target_and_source(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_target_unblockable_delayed_destruction(catalog, face, ability, true)
}

pub(super) fn render_chosen_snow_landwalk_with_delayed_return(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != crate::AbilityKind::Activated
        || ability.trigger.is_some()
        || !ability.additional_costs.is_empty()
        || !ability.static_contributions.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "chosen snow landwalk activation",
        ));
    }
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "chosen snow landwalk target",
        ));
    };
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "chosen snow landwalk resolution",
        ))?;
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "chosen snow landwalk contribution",
        ));
    };
    let contribution =
        catalog
            .program(*contribution)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered chosen snow landwalk contribution",
            ))?;
    if !matches!(
        crate::decode_static_operation(contribution),
        Ok(crate::StaticOperation::GrantCapturedSnowLandTypeLandwalk {
            target_capture: 1,
            land_type_capture: 0,
        })
    ) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "chosen snow landwalk contribution operation",
        ));
    }
    let boundary = chosen_snow_landwalk_schedule(program)?;
    let Some((payload, _)) =
        super::schedule_payload::linked_payload(catalog, ability, Some(boundary))
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "chosen snow landwalk linked return",
        ));
    };
    if !matches!(
        payload.action,
        super::schedule_payload::PayloadAction::OwnerHand
    ) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "chosen snow landwalk linked payload",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Choose a land type. Target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(
        " gains snow landwalk of the chosen type until end of turn. Return that creature to its owner's hand at the beginning of the next end step.",
    );
    Ok(output.finish())
}

pub(super) fn chosen_snow_landwalk_schedule(
    program: &vizier_rules::Program,
) -> Result<ScheduleBoundaryKind, RulesTextErrorKind> {
    let [target, player, ability] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "chosen snow landwalk parameters",
        ));
    };
    let expected_captures = [
        CaptureSpec {
            tag: 1,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        },
        CaptureSpec {
            tag: 0,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        },
    ];
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::Select {
            out: options,
            selector: SelectorKind::LandTypeOptions,
            inputs: option_inputs,
            maximum: 17,
        },
        Operation::Choose {
            out: chosen,
            player: chooser,
            options: choice_options,
            kind: DecisionKind::LandType,
            continuation_slot: 0,
            maximum: 1,
        },
        Operation::Capture {
            capture_tag: 1,
            value: captured_target,
        },
        Operation::Capture {
            capture_tag: 0,
            value: captured_land_type,
        },
        Operation::ConstDuration {
            out: duration,
            value: vizier_rules::DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: continuous_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ConstScheduleBoundary {
            out: boundary,
            value,
        },
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            inputs: schedule_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "chosen snow landwalk operations",
        ));
    };
    if program.kind != ProgramKind::Resolution
        || target.value_type != ValueType::Target
        || player.value_type != ValueType::Player
        || ability.value_type != ValueType::Ability
        || program.captures != expected_captures
        || *validated != *target
        || !option_inputs.is_empty()
        || options.value_type != ValueType::DecisionOptionSet
        || chosen.value_type != ValueType::Int
        || *chooser != *player
        || *choice_options != *options
        || *captured_target != *target
        || *captured_land_type != *chosen
        || duration.value_type != ValueType::Duration
        || continuous_inputs.as_slice() != [*ability, *duration]
        || boundary.value_type != ValueType::ScheduleBoundary
        || *value != ScheduleBoundaryKind::any(ScheduleStep::End)
        || schedule_inputs.as_slice() != [*ability, *boundary]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "chosen snow landwalk operands",
        ));
    }
    Ok(*value)
}

fn render_target_unblockable_delayed_destruction(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    destroys_source: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "target unblockable delayed-destruction activation",
        ))?;
    if !activation.taps_source
        || activation
            .mana_cost
            .and_then(|id| catalog.cost(id))
            .is_none()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target unblockable delayed-destruction activation axes",
        ));
    }
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target unblockable target",
        ));
    };
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "target unblockable delayed-destruction resolution",
        ))?;
    if program.kind != ProgramKind::Resolution
        || !program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ScheduleProgram,
                    ..
                }
            )
        })
        || !matches!(
            target.predicate,
            TargetPredicate::PermanentCharacteristics { .. } | TargetPredicate::PermanentTypes(_)
        )
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target unblockable delayed-destruction typed schedule",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" can't be blocked this turn. Destroy it");
    if destroys_source {
        output.text(" and this creature");
    }
    output.text(" at end of combat.");
    Ok(output.finish())
}

pub(super) fn render_end_of_combat_destroy_related(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    validate_end_of_combat_trigger(ability)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "end-of-combat related-destruction resolution",
        ))?;
    if !ability.targets.is_empty()
        || !super::decode::ProgramDecoder::new(program)?
            .destroy_related_objects(ObjectRelationKind::CombatOpponent)?
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "end-of-combat related-destruction typed operation",
        ));
    }
    Ok(vec![RulesTextToken::Text(
        "At end of combat, destroy all creatures blocking or blocked by this creature.".to_owned(),
    )])
}

pub(super) fn render_end_of_combat_paralyze_related(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    validate_end_of_combat_trigger(ability)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "end-of-combat related-paralyzation resolution",
        ))?;
    if !matches!(
        crate::decode_created_replacement(program),
        Some(crate::CreatedReplacement::UntapDuringControllersUntapStepWhileCounter { .. })
    ) || ability.programs.continuous.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "end-of-combat related-paralyzation typed operation",
        ));
    }
    Ok(vec![RulesTextToken::Text(
        "At end of combat, put a paralyzation counter on each creature blocking or blocked by this creature and tap those creatures. Each of those creatures doesn't untap during its controller's untap step for as long as it has a paralyzation counter on it. Each of those creatures gains \"{4}: Remove a paralyzation counter from this creature.\"".to_owned(),
    )])
}

fn validate_end_of_combat_trigger(ability: &AbilityDefinition) -> Result<(), RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "end-of-combat trigger",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::EndOfCombat)
        || !trigger.additional_events.is_empty()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::Any
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "end-of-combat trigger",
        ));
    }
    Ok(())
}
