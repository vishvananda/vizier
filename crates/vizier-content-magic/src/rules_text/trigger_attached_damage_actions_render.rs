use vizier_rules::{ActionKind, Operation, ValueType};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr, TargetPredicate,
    TriggerCapture, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

use super::{ProgramDecoder, RulesTextErrorKind, RulesTextToken, TokenBuilder, attached_subject};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached damage action trigger",
        ))?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached damage action resolution",
        ))?;
    let mut output = TokenBuilder::default();
    match (
        trigger.subject,
        trigger.object_filter.as_ref(),
        trigger.captures.as_slice(),
    ) {
        (
            TriggerSubject::AttachedObject,
            Some(TargetPredicate::PermanentTypes(types)),
            [TriggerCapture::DamageRecipientObject],
        ) if catalog
            .registries
            .card_types
            .id_for("Creature")
            .is_some_and(|creature| types == &[creature])
            && valid_damage_trigger(trigger, TriggerControllerScope::Any) =>
        {
            validate_destroy_event_recipient(program)?;
            output.text("Whenever ");
            output.extend(attached_subject(catalog, face, false)?);
            output.text(" deals damage to a creature, destroy the other creature.");
        }
        (
            TriggerSubject::AttachedObject,
            Some(TargetPredicate::Player),
            [TriggerCapture::DefendingPlayer],
        ) if valid_damage_trigger(trigger, TriggerControllerScope::Any) => {
            validate_discard_two(program)?;
            output.text("Whenever ");
            output.extend(attached_subject(catalog, face, false)?);
            output.text(" deals damage to a player, that player discards two cards.");
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "attached damage action trigger axes",
            ));
        }
    }
    Ok(output.finish())
}

fn valid_damage_trigger(
    trigger: &crate::TriggerDefinition,
    controller_scope: TriggerControllerScope,
) -> bool {
    trigger.event == TriggerEventKind::Damage
        && trigger.controller_scope == controller_scope
        && trigger.additional_events.is_empty()
        && trigger.step.is_none()
        && trigger.source_tap_condition == crate::SourceTapCondition::Any
        && trigger.activation_cost_filter == crate::TriggerActivationCostFilter::Any
        && trigger.activation_kind_filter == crate::TriggerActivationKindFilter::Any
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Any
        && !trigger.exclude_source
        && trigger.observation_condition.is_none()
}

fn validate_destroy_event_recipient(
    program: &vizier_rules::Program,
) -> Result<(), RulesTextErrorKind> {
    let [recipient] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "damage recipient parameter",
        ));
    };
    if program.kind != vizier_rules::ProgramKind::TriggerResolution
        || recipient.value_type != ValueType::Object
        || !program.captures.is_empty()
        || !matches!(
            program.operations.as_slice(),
            [
                Operation::AsTarget { out: target, input },
                Operation::ConstBool { out: regeneration, value: true },
                Operation::ApplyAction {
                    kind: ActionKind::DestroyObject, inputs,
                    continuation_slot: None, item_bound: 1,
                },
                Operation::Return,
            ] if recipient == input
                && inputs == &[*target, *regeneration]
        )
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "damage recipient destruction program",
        ));
    }
    Ok(())
}

fn validate_discard_two(program: &vizier_rules::Program) -> Result<(), RulesTextErrorKind> {
    if program.kind != vizier_rules::ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || !program
            .parameters
            .iter()
            .map(|parameter| parameter.value_type)
            .eq([ValueType::Player])
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "damaged player discard parameters",
        ));
    }
    let decoder = ProgramDecoder::new(program)?;
    let [player, chooser, count] = decoder.action(ActionKind::TargetHandDiscardByChooser)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "damaged player discard operands",
        ));
    };
    decoder.require_player_parameter(*player)?;
    if player != chooser
        || decoder.number(*count)? != NumberExpr::Constant(2)
        || !matches!(program.operations.as_slice(), [
            Operation::ConstInt { out, value: 2 },
            Operation::ApplyAction { kind: ActionKind::TargetHandDiscardByChooser, inputs,
                continuation_slot: Some(0), item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS },
            Operation::Return,
        ] if out == count && inputs == &[*player, *chooser, *count])
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "damaged player discard count",
        ));
    }
    Ok(())
}
