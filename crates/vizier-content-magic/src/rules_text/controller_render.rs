use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, DurationKind, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    ObjectRelationKind, Operation, Program, ProgramKind, SelectorKind, ValueType,
};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, ResolutionPaymentCost,
    ResolutionPaymentOutcome, SourceTapCondition, StaticOperation, TargetControllerRelation,
    TargetOwnerRelation, TargetPredicate, TriggerControllerScope, TriggerEventKind, TriggerPlayer,
    TriggerStep, TriggerSubject, decode_static_operation,
};

use super::decode::ProgramDecoder;
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, mana_cost_tokens, object_subject,
    source_subject, target_phrase,
};
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render_unique_life_leader_control(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "life-leader controller trigger",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.condition_program.is_none()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller-upkeep life-leader trigger",
        ));
    }
    let condition = trigger
        .condition_program
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "life-leader condition program",
        ))?;
    decode_life_leader_condition(condition)?;
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "life-leader controller resolution",
        ))?;
    decode_life_leader_resolution(resolution)?;
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one captured controller contribution",
        ));
    };
    let contribution =
        catalog
            .program(*contribution)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "captured controller contribution program",
            ))?;
    if decode_static_operation(contribution)
        != Ok(StaticOperation::SetCapturedController {
            target_capture: 0,
            controller_capture: 1,
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured player controller contribution",
        ));
    }

    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, if a player has more life than each other player, the player with the most life gains control of ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    Ok(output.finish())
}

pub(super) fn render_even_count_control_change(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "even-count controller trigger",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.observation_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-controller even-count trigger",
        ));
    }
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one even-count control target",
        ));
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.predicate != crate::TargetPredicate::OpponentPlayer
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "opponent even-count control target",
        ));
    }
    let resolution = resolution_program(catalog, ability)?;
    let even = decode_parity_control_change_resolution(resolution)?;
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one even-count controller contribution",
        ));
    };
    let contribution =
        catalog
            .program(*contribution)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "even-count controller contribution program",
            ))?;
    if decode_static_operation(contribution)
        != Ok(StaticOperation::SetCapturedController {
            target_capture: 0,
            controller_capture: 1,
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "even-count controller contribution",
        ));
    }

    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, target opponent gains control of ");
    output.extend(object_subject(catalog, face, false));
    output.text(" if the number of permanents is ");
    output.text(if even { "even." } else { "odd." });
    Ok(output.finish())
}

pub(super) fn render_gain_control(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "gain-control resolution",
        ))?;
    let duration = ProgramDecoder::new(resolution)?.continuous_effect_duration()?;
    let DurationKind::WhileConditions(conditions) = duration else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "conditional gain-control duration",
        ));
    };
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one gain-control target",
        ));
    };
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one gain-control contribution",
        ));
    };
    let contribution =
        catalog
            .program(*contribution)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered gain-control contribution",
            ))?;
    if decode_static_operation(contribution)
        != Ok(StaticOperation::SetCapturedController {
            target_capture: 0,
            controller_capture: 1,
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured gain-control contribution",
        ));
    }

    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Gain control of target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" for as long as ");
    // Duration conditions are sorted for their typed representation, whose
    // enum order is not the canonical Oracle-text order. A controller lock
    // reads before the source state it is paired with.
    let mut conditions = conditions;
    conditions.sort_by_key(|condition| duration_condition_render_order(*condition));
    for (index, condition) in conditions.iter().enumerate() {
        if index != 0 {
            output.text(" and ");
        }
        render_duration_condition(&mut output, catalog, face, *condition);
    }
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

const fn duration_condition_render_order(condition: vizier_rules::DurationCondition) -> u8 {
    match condition {
        vizier_rules::DurationCondition::ObjectControlledBy { .. } => 0,
        vizier_rules::DurationCondition::ObjectIsTapped { .. } => 1,
        vizier_rules::DurationCondition::CompareCharacteristics { .. } => 2,
        vizier_rules::DurationCondition::ObjectHasCounter { .. } => 3,
        vizier_rules::DurationCondition::ObjectInState { .. } => 4,
    }
}

pub(super) fn render_gain_control_while_source(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source-bounded gain-control resolution",
        ))?;
    let decoder = ProgramDecoder::new(resolution)?;
    let duration = decoder.continuous_effect_duration()?;
    if !matches!(
        duration,
        DurationKind::WhileSource | DurationKind::Permanent
    ) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-bounded gain-control duration",
        ));
    }
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one source-bounded gain-control target",
        ));
    };
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one source-bounded gain-control contribution",
        ));
    };
    let contribution =
        catalog
            .program(*contribution)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "source-bounded gain-control contribution program",
            ))?;
    if decode_static_operation(contribution)
        != Ok(StaticOperation::SetCapturedController {
            target_capture: 0,
            controller_capture: 1,
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-bounded gain-control contribution",
        ));
    }
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Gain control of target ");
    output.extend(target_phrase(catalog, target)?);
    if duration == DurationKind::WhileSource {
        output.text(" for as long as ");
        output.extend(object_subject(catalog, face, false));
        output.text(" remains on the battlefield.");
    } else {
        output.text(".");
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_gain_control_unless_opponent_pays_while_source(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "payment-bounded gain-control resolution",
        ))?;
    let decoder = ProgramDecoder::new(resolution)?;
    decoder.require_continuous_effect(&DurationKind::WhileSource)?;
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one payment-bounded gain-control target",
        ));
    };
    let artifact = catalog.registries.card_types.id_for("Artifact").ok_or(
        RulesTextErrorKind::InvalidProgramShape("artifact target card type"),
    )?;
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.chooser != crate::TargetChooser::AbilityController
        || !matches!(&target.predicate, TargetPredicate::PermanentTypes(types) if types.as_slice() == [artifact])
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "payment-bounded artifact target",
        ));
    }
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one payment-bounded gain-control contribution",
        ));
    };
    let contribution =
        catalog
            .program(*contribution)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "payment-bounded gain-control contribution",
            ))?;
    if decode_static_operation(contribution)
        != Ok(StaticOperation::SetCapturedController {
            target_capture: 0,
            controller_capture: 1,
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "payment-bounded gain-control operation",
        ));
    }
    let payment =
        ability
            .resolution_payment
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "opponent payment stage",
            ))?;
    let ResolutionPaymentCost::Fixed(cost) = &payment.cost else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "fixed opponent payment cost",
        ));
    };
    if payment.payer != TriggerPlayer::FirstWillingOpponent
        || payment.effect_on != ResolutionPaymentOutcome::Declined
        || payment.preparation_program.is_some()
        || payment.alternate_program.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "opponent payment stage shape",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Unless an opponent pays ");
    output.extend(mana_cost_tokens(catalog, *cost)?);
    output.text(", gain control of target artifact for as long as ");
    output.extend(object_subject(catalog, face, false));
    output.text(" remains on the battlefield.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_gain_control_while_source_tapped(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "tapped-source gain-control resolution",
        ))?;
    let decoder = ProgramDecoder::new(resolution)?;
    decoder.require_continuous_effect(&DurationKind::WhileSourceRemainsTapped)?;
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one tapped-source gain-control target",
        ));
    };
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::InvalidProgramShape("creature target card type"),
    )?;
    let valid_target = matches!(
        &target.predicate,
        TargetPredicate::PermanentCharacteristics {
            required_types,
            required_supertypes: _,
            required_subtypes,
            required_keywords,
            required_colors,
            excluded_types,
            excluded_colors,
            excluded_supertypes,
            excluded_subtypes,
            excluded_keywords,
            controller: TargetControllerRelation::OpponentOfSourceController,
            owner: TargetOwnerRelation::Any,
            nontoken: false,
            attacking: None,
            exclude_source: false,
            comparisons,
            ..
        } if target.minimum == 1
            && target.maximum == 1
            && target.distinct
            && target.chooser == crate::TargetChooser::OpponentChosenByAbilityController
            && required_types.as_slice() == [creature]
            && required_subtypes.is_empty()
            && required_keywords.is_empty()
            && required_colors.is_empty()
            && excluded_types.is_empty()
            && excluded_colors.is_empty()
            && excluded_supertypes.is_empty()
            && excluded_subtypes.is_empty()
            && excluded_keywords.is_empty()
            && comparisons.is_empty()
    );
    if !valid_target {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "opponent-chosen creature target",
        ));
    }
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one tapped-source gain-control contribution",
        ));
    };
    let contribution =
        catalog
            .program(*contribution)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "tapped-source gain-control contribution",
            ))?;
    if decode_static_operation(contribution)
        != Ok(StaticOperation::SetCapturedController {
            target_capture: 0,
            controller_capture: 1,
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "tapped-source gain-control operation",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("For as long as ");
    output.extend(object_subject(catalog, face, false));
    output.text(
        " remains tapped, gain control of target creature of an opponent's choice they control.",
    );
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_gain_control_and_delayed_destroy(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let resolution = resolution_program(catalog, ability)?;
    let [target, source, ability_parameter, controller_parameter] =
        resolution.parameters.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-release control parameters",
        ));
    };
    if target.value_type != ValueType::Target
        || source.value_type != ValueType::Object
        || ability_parameter.value_type != ValueType::Ability
        || controller_parameter.value_type != ValueType::Player
        || resolution.kind != ProgramKind::Resolution
        || resolution.captures
            != [
                CaptureSpec {
                    tag: 0,
                    kind: CaptureKind::LockedTarget,
                    value_type: ValueType::Target,
                },
                CaptureSpec {
                    tag: 1,
                    kind: CaptureKind::SourceAtCreation,
                    value_type: ValueType::Object,
                },
                CaptureSpec {
                    tag: 2,
                    kind: CaptureKind::ChosenValue,
                    value_type: ValueType::Target,
                },
            ]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-release control parameters",
        ));
    }
    let decoder = ProgramDecoder::new(resolution)?;
    let [continuous_ability, duration_register] =
        decoder.unique_action(ActionKind::CreateContinuousEffect)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-release continuous control",
        ));
    };
    let [delayed_ability, delayed_source, delayed_duration] =
        decoder.unique_action(ActionKind::CreateDelayedTriggeredAbility)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-release delayed destruction",
        ));
    };
    let delayed_source_tracks_source = resolution.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::AsTarget { out, input }
                if *out == *delayed_source && *input == *source
        )
    });
    if continuous_ability != ability_parameter
        || delayed_ability != ability_parameter
        || !delayed_source_tracks_source
        || delayed_duration != duration_register
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-release control operands",
        ));
    }
    if !resolution.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::AsTarget { input, .. }
                if *input == *controller_parameter
        )
    }) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-release controller parameter",
        ));
    }
    let duration = decoder.continuous_effect_duration()?;
    if duration
        != DurationKind::WhileConditions(vec![
            vizier_rules::DurationCondition::ObjectControlledBy {
                object: vizier_rules::DurationObject::Source,
                player: vizier_rules::DurationPlayer::EffectController,
            },
        ])
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-release control duration",
        ));
    }
    let [target_group] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-release control target",
        ));
    };
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-release control contribution",
        ));
    };
    let contribution =
        catalog
            .program(*contribution)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "source-release control contribution",
            ))?;
    if decode_static_operation(contribution)
        != Ok(StaticOperation::SetCapturedController {
            target_capture: 0,
            controller_capture: 2,
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-release control contribution",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Gain control of target ");
    output.extend(target_phrase(catalog, target_group)?);
    output.text(" for as long as you control ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(". When ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(" leaves the battlefield or becomes untapped, destroy that creature. It can't be regenerated.");
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source-release activation",
        ))?;
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

pub(super) fn render_gain_control_related_combat_objects_while_source(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "related combat control trigger",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::EndOfCombat)
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::Source
        || !trigger.additional_events.is_empty()
        || !ability.targets.is_empty()
        || ability.programs.continuous.len() != 1
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "related combat control trigger shape",
        ));
    }
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "related combat control resolution",
        ))?;
    if !is_related_combat_control_resolution(resolution) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "related combat control resolution shape",
        ));
    }
    let contribution = catalog.program(ability.programs.continuous[0]).ok_or(
        RulesTextErrorKind::InvalidProgramShape("related combat control contribution"),
    )?;
    if decode_static_operation(contribution)
        != Ok(StaticOperation::SetCapturedController {
            target_capture: 0,
            controller_capture: 1,
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "related combat control contribution shape",
        ));
    }
    Ok(vec![RulesTextToken::Text(
        "At end of combat, gain control of all creatures blocking this creature for as long as you control this creature."
            .to_owned(),
    )])
}

fn is_related_combat_control_resolution(program: &Program) -> bool {
    let [source, ability, controller] = program.parameters.as_slice() else {
        return false;
    };
    let [target_capture, controller_capture] = program.captures.as_slice() else {
        return false;
    };
    let [
        Operation::ConstInt {
            out: relation,
            value: relation_value,
        },
        Operation::Select {
            out: related,
            selector: SelectorKind::RelatedObjectsOfObject,
            inputs: related_inputs,
            maximum: related_maximum,
        },
        Operation::Select {
            out: blockers,
            selector: SelectorKind::ObjectsInSetBlocking,
            inputs: blocker_inputs,
            maximum: blocker_maximum,
        },
        Operation::ForEach {
            collection,
            item,
            maximum: iteration_maximum,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    if program.kind != ProgramKind::TriggerResolution
        || source.value_type != ValueType::Object
        || ability.value_type != ValueType::Ability
        || controller.value_type != ValueType::Player
        || relation.value_type != ValueType::Int
        || *relation_value != ObjectRelationKind::CombatOpponent.runtime_tag()
        || related.value_type != ValueType::ObjectSet
        || related_inputs.as_slice() != [*source, *relation]
        || *related_maximum != MAXIMUM_BOUNDED_ITEMS
        || blockers.value_type != ValueType::ObjectSet
        || blocker_inputs.as_slice() != [*related]
        || *blocker_maximum != MAXIMUM_BOUNDED_ITEMS
        || collection != blockers
        || item.value_type != ValueType::Object
        || *iteration_maximum != MAXIMUM_BOUNDED_ITEMS
        || target_capture.tag != 0
        || target_capture.kind != CaptureKind::LockedTarget
        || target_capture.value_type != ValueType::Target
        || controller_capture.tag != 1
        || controller_capture.kind != CaptureKind::ChosenValue
        || controller_capture.value_type != ValueType::Target
    {
        return false;
    }
    let [
        Operation::AsTarget {
            out: target,
            input: target_input,
        },
        Operation::AsTarget {
            out: controller_target,
            input: controller_input,
        },
        Operation::Capture {
            capture_tag: target_tag,
            value: captured_target,
        },
        Operation::Capture {
            capture_tag: controller_tag,
            value: captured_controller,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::WhileConditions(conditions),
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: action_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = operations.as_slice()
    else {
        return false;
    };
    conditions.as_slice()
        == [vizier_rules::DurationCondition::ObjectControlledBy {
            object: vizier_rules::DurationObject::Source,
            player: vizier_rules::DurationPlayer::EffectController,
        }]
        && target.value_type == ValueType::Target
        && *target_input == *item
        && controller_target.value_type == ValueType::Target
        && *controller_input == *controller
        && *target_tag == target_capture.tag
        && *captured_target == *target
        && *controller_tag == controller_capture.tag
        && *captured_controller == *controller_target
        && duration.value_type == ValueType::Duration
        && action_inputs.as_slice() == [*ability, *duration]
}

fn resolution_program<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a vizier_rules::Program, RulesTextErrorKind> {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "gain-control resolution",
        ))
}

fn decode_parity_control_change_resolution(
    program: &vizier_rules::Program,
) -> Result<bool, RulesTextErrorKind> {
    let [source, ability, target] = program.parameters.as_slice() else {
        return Err(invalid_even_count_resolution());
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        count @ ..,
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid_even_count_resolution());
    };
    let Some((parity, even)) =
        super::trigger_dynamic_render::decode_permanent_count_parity_test(count)
    else {
        return Err(invalid_even_count_resolution());
    };
    if program.kind != ProgramKind::TriggerResolution
        || ability.value_type != ValueType::Ability
        || target.value_type != ValueType::Target
        || source.value_type != ValueType::Object
        || validated != target
        || *condition != parity
        || !else_operations.is_empty()
    {
        return Err(invalid_even_count_resolution());
    }
    let [
        Operation::Capture {
            capture_tag: 0,
            value: captured_source,
        },
        Operation::Capture {
            capture_tag: 1,
            value: captured_controller,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::Permanent,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = then_operations.as_slice()
    else {
        return Err(invalid_even_count_resolution());
    };
    if captured_source != source
        || captured_controller != target
        || duration.value_type != ValueType::Duration
        || inputs.as_slice() != [*ability, *duration]
    {
        return Err(invalid_even_count_resolution());
    }
    Ok(even)
}

const fn invalid_even_count_resolution() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("typed permanent-count controller resolution")
}

fn render_duration_condition(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    condition: vizier_rules::DurationCondition,
) {
    match condition {
        vizier_rules::DurationCondition::ObjectHasCounter { object, counter } => {
            render_duration_object(output, catalog, face, object, false);
            output.text(" has ");
            output.text(counter.source_article());
            output.text(counter.source_phrase());
            output.text(" on it");
        }
        vizier_rules::DurationCondition::ObjectIsTapped { object } => {
            render_duration_object(output, catalog, face, object, false);
            output.text(" remains tapped");
        }
        vizier_rules::DurationCondition::ObjectInState { object, fact } => {
            render_duration_object(output, catalog, face, object, false);
            // Only an enchanted or equipped interval is lowered.
            output.text(if fact == vizier_rules::ObjectStateFact::Equipped {
                " is equipped"
            } else {
                " is enchanted"
            });
        }
        vizier_rules::DurationCondition::ObjectControlledBy { object, player } => {
            match player {
                vizier_rules::DurationPlayer::EffectController => output.text("you control "),
                vizier_rules::DurationPlayer::PermittedPlayer => {
                    output.text("that player controls ");
                }
            }
            render_duration_object(output, catalog, face, object, false);
        }
        vizier_rules::DurationCondition::CompareCharacteristics {
            left_object,
            left,
            comparison,
            right_object,
            right,
        } => {
            render_duration_object(output, catalog, face, left_object, true);
            render_duration_characteristic(output, left);
            output.text(" remains ");
            match comparison {
                vizier_rules::DurationComparison::LessThanOrEqual => {
                    output.text("less than or equal to ");
                }
            }
            render_duration_object(output, catalog, face, right_object, true);
            render_duration_characteristic(output, right);
        }
    }
}

fn render_duration_object(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    object: vizier_rules::DurationObject,
    possessive: bool,
) {
    match object {
        vizier_rules::DurationObject::Source => output.extend(object_subject(catalog, face, false)),
        vizier_rules::DurationObject::Affected => output.text("that creature"),
    }
    if possessive {
        output.text("'s ");
    }
}

fn render_duration_characteristic(
    output: &mut TokenBuilder,
    characteristic: vizier_rules::DurationCharacteristic,
) {
    match characteristic {
        vizier_rules::DurationCharacteristic::Power => output.text("power"),
    }
}

fn decode_life_leader_condition(program: &vizier_rules::Program) -> Result<(), RulesTextErrorKind> {
    let [source, controller] = program.parameters.as_slice() else {
        return Err(invalid_condition());
    };
    let [
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: player_inputs,
            maximum: player_maximum,
        },
        Operation::Select {
            out: leaders,
            selector: SelectorKind::PlayersInSetWithUniqueGreatestLifeTotal,
            inputs: leader_inputs,
            maximum: leader_maximum,
        },
        Operation::ForEach {
            collection,
            item: leader,
            maximum: iteration_maximum,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        Operation::Fail { code: 1 },
    ] = program.operations.as_slice()
    else {
        return Err(invalid_condition());
    };
    if program.kind != ProgramKind::TriggerCondition
        || !program.captures.is_empty()
        || source.value_type != ValueType::Object
        || controller.value_type != ValueType::Player
        || players.value_type != ValueType::PlayerSet
        || leaders.value_type != ValueType::PlayerSet
        || leader.value_type != ValueType::Player
        || !player_inputs.is_empty()
        || *player_maximum != MAXIMUM_BOUNDED_ITEMS
        || leader_inputs.as_slice() != [*players]
        || *leader_maximum != 1
        || collection != leaders
        || *iteration_maximum != 1
        || !matches!(operations.as_slice(), [Operation::Return])
    {
        return Err(invalid_condition());
    }
    Ok(())
}

fn decode_life_leader_resolution(
    program: &vizier_rules::Program,
) -> Result<(), RulesTextErrorKind> {
    let [source, ability] = program.parameters.as_slice() else {
        return Err(invalid_resolution());
    };
    let [target_capture, controller_capture] = program.captures.as_slice() else {
        return Err(invalid_resolution());
    };
    let [
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: player_inputs,
            maximum: player_maximum,
        },
        Operation::Select {
            out: leaders,
            selector: SelectorKind::PlayersInSetWithUniqueGreatestLifeTotal,
            inputs: leader_inputs,
            maximum: leader_maximum,
        },
        Operation::ForEach {
            collection,
            item: leader,
            maximum: iteration_maximum,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid_resolution());
    };
    let [
        Operation::AsTarget {
            out: controller,
            input: controller_input,
        },
        Operation::Capture {
            capture_tag: 0,
            value: captured_source,
        },
        Operation::Capture {
            capture_tag: 1,
            value: captured_controller,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::Permanent,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: action_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = operations.as_slice()
    else {
        return Err(invalid_resolution());
    };
    if program.kind != ProgramKind::TriggerResolution
        || source.value_type != ValueType::Object
        || ability.value_type != ValueType::Ability
        || target_capture.tag != 0
        || target_capture.kind != CaptureKind::SourceAtCreation
        || target_capture.value_type != ValueType::Object
        || controller_capture.tag != 1
        || controller_capture.kind != CaptureKind::ChosenValue
        || controller_capture.value_type != ValueType::Target
        || players.value_type != ValueType::PlayerSet
        || leaders.value_type != ValueType::PlayerSet
        || leader.value_type != ValueType::Player
        || controller.value_type != ValueType::Target
        || duration.value_type != ValueType::Duration
        || !player_inputs.is_empty()
        || *player_maximum != MAXIMUM_BOUNDED_ITEMS
        || leader_inputs.as_slice() != [*players]
        || *leader_maximum != 1
        || collection != leaders
        || *iteration_maximum != 1
        || controller_input != leader
        || captured_source != source
        || captured_controller != controller
        || action_inputs.as_slice() != [*ability, *duration]
    {
        return Err(invalid_resolution());
    }
    Ok(())
}

const fn invalid_condition() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("typed unique life-leader trigger condition")
}

const fn invalid_resolution() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("typed unique life-leader controller resolution")
}
