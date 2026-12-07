use vizier_rules::{
    ActionKind, DurationKind, Operation, Program, ProgramKind, QueryKind, RegionKind, ValueType,
};

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, DefinitionCatalog,
    SourceTapCondition, TargetPredicate, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

use super::{RulesTextErrorKind, RulesTextToken, TokenBuilder};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached damage control trigger");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || !ability.targets.is_empty()
        || trigger.event != TriggerEventKind::Damage
        || trigger.step.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.object_filter != Some(TargetPredicate::PermanentTypes(vec![creature]))
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::AttachedDamageRecipientObject
        || trigger.observation_condition.is_some()
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached damage control trigger axes",
        ));
    }
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    validate_resolution(resolution)?;
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(invalid());
    };
    let contribution = catalog.program(*contribution).ok_or_else(invalid)?;
    if crate::decode_static_operation(contribution)
        != Ok(crate::StaticOperation::SetCapturedController {
            target_capture: 0,
            controller_capture: 1,
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached damage control contribution",
        ));
    }

    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(crate::rules_text::fragments::attached_subject(
        catalog, face, false,
    )?);
    output.text(" deals damage to a creature, gain control of the other creature for as long as ");
    output.extend(crate::rules_text::fragments::object_subject(
        catalog, face, false,
    ));
    output.text(" remains on the battlefield.");
    Ok(output.finish())
}

fn validate_resolution(program: &Program) -> Result<(), RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("attached control source interval and captures");
    let [subject, ability, controller, source] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ResolveRegion {
            out: region,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::Query {
            out: present,
            kind: QueryKind::ObjectInRegion,
            inputs: present_inputs,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let [
        Operation::AsTarget {
            out: recipient,
            input: recipient_input,
        },
        Operation::AsTarget {
            out: player,
            input: player_input,
        },
        Operation::Capture {
            capture_tag: 0,
            value: captured_recipient,
        },
        Operation::Capture {
            capture_tag: 1,
            value: captured_player,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::WhileSource,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = then_operations.as_slice()
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::TriggerResolution
        || subject.value_type != ValueType::Object
        || ability.value_type != ValueType::Ability
        || controller.value_type != ValueType::Player
        || source.value_type != ValueType::Object
        || region.value_type != ValueType::Region
        || present.value_type != ValueType::Bool
        || recipient.value_type != ValueType::Target
        || player.value_type != ValueType::Target
        || duration.value_type != ValueType::Duration
        || present_inputs.as_slice() != [*source, *region]
        || condition != present
        || !else_operations.is_empty()
        || recipient_input != subject
        || player_input != controller
        || captured_recipient != recipient
        || captured_player != player
        || inputs.as_slice() != [*ability, *duration]
    {
        return Err(invalid());
    }
    Ok(())
}
