//! Rules text for combat damage triggers that produce mana lasting through the turn.
use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, ManaSymbol, RulesTextToken,
    TargetPredicate, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{ActionKind, CaptureKind, Operation, ProgramKind, SelectorKind, ValueType};

use super::super::fragments::TokenBuilder;
use super::super::token::RulesTextErrorKind;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let Some(trigger) = ability.trigger.as_ref() else {
        return Ok(None);
    };
    if trigger.event == TriggerEventKind::TurnsFaceUp {
        return render_face_up(catalog, face, ability).map(Some);
    }
    if trigger.event != TriggerEventKind::Damage
        || trigger.subject != TriggerSubject::SourceCombatDamage
        || trigger.object_filter != Some(TargetPredicate::Player)
        || trigger.controller_scope != TriggerControllerScope::Any
    {
        return Ok(None);
    }
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return Ok(None);
    };
    if !program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs, ..
            } if inputs.len() == 4
        )
    }) {
        return Ok(None);
    }
    let [controller, amount] = program.parameters.as_slice() else {
        return Err(invalid("turn-lived mana parameters"));
    };
    let [
        Operation::Capture {
            capture_tag,
            value: captured_controller,
        },
        Operation::ConstInt {
            out: resource,
            value: mana_kind,
        },
        Operation::ConstInt {
            out: expiry,
            value: expiry_tag,
        },
        Operation::ApplyAction {
            kind: ActionKind::AddResource,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid("turn-lived mana action"));
    };
    let [capture] = program.captures.as_slice() else {
        return Err(invalid("turn-lived mana controller capture"));
    };
    let [recipient, action_resource, action_amount, action_expiry] = inputs.as_slice() else {
        return Err(invalid("turn-lived mana action inputs"));
    };
    if program.kind != ProgramKind::TriggerResolution
        || ability.kind != crate::AbilityKind::Triggered
        || !ability.targets.is_empty()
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
        || trigger.observation_condition.is_some()
        || !trigger.captures.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || controller.value_type != ValueType::Player
        || amount.value_type != ValueType::Int
        || *captured_controller != *controller
        || capture.tag != *capture_tag
        || capture.kind != CaptureKind::ControllerAtCreation
        || capture.value_type != ValueType::Player
        || *recipient != *controller
        || *action_resource != *resource
        || *action_amount != *amount
        || *action_expiry != *expiry
        || *expiry_tag != i64::from(vizier_rules::ResourceLifetime::Turn.tag())
        || ability.active_zones.zones != [AbilityZone::Battlefield]
    {
        return Err(invalid("turn-lived mana trigger contract"));
    }

    let kind = super::super::decode_support::decode_mana_kind(*mana_kind)?;
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(super::super::fragments::object_subject(
        catalog, face, false,
    ));
    output.text(" deals combat damage to a player, add that much ");
    output.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(kind)));
    output.text(". Until end of turn, you don't lose this mana as steps and phases end.");
    Ok(Some(output.finish()))
}

pub(in crate::rules_text) fn render_face_up(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid_shape = || RulesTextErrorKind::InvalidProgramShape("face-up turn-lived mana");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid_shape)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid_shape)?;
    let [player] = program.parameters.as_slice() else {
        return Err(invalid_shape());
    };
    let [
        Operation::Capture {
            capture_tag,
            value: captured_controller,
        },
        Operation::Select {
            out: options,
            selector: SelectorKind::ColorOptions,
            inputs,
            maximum: 5,
        },
        Operation::Choose {
            out: color,
            player: chooser,
            options: chosen_options,
            kind: vizier_rules::DecisionKind::Color,
            continuation_slot: 0,
            maximum: 1,
        },
        Operation::ConstInt {
            out: amount,
            value: 2,
        },
        Operation::ConstInt {
            out: expiry,
            value: expiry_tag,
        },
        Operation::ApplyAction {
            kind: ActionKind::ProduceColoredMana,
            inputs: action_inputs,
            continuation_slot: None,
            item_bound: 2,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid_shape());
    };
    let [recipient, action_color, action_amount, action_expiry] = action_inputs.as_slice() else {
        return Err(invalid_shape());
    };
    let [color_capture] = program.captures.as_slice() else {
        return Err(invalid_shape());
    };
    let land = catalog
        .registries
        .card_types
        .id_for("Land")
        .ok_or_else(invalid_shape)?;
    if ability.kind != crate::AbilityKind::Triggered
        || trigger.event != TriggerEventKind::TurnsFaceUp
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::SourceController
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
        || trigger.observation_condition.is_some()
        || !trigger.captures.is_empty()
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.activation.is_some()
        || !ability.additional_costs.is_empty()
        || ability.mode_choice.is_some()
        || ability.link.is_some()
        || ability.resolution_object_choice.is_some()
        || ability.resolution_number_choice.is_some()
        || ability.resolution_subgame.is_some()
        || !ability.resolution_objects.is_empty()
        || !ability.resolution_mana_spend_restrictions.is_empty()
        || !ability.static_contributions.is_empty()
        || program.kind != ProgramKind::TriggerResolution
        || program.parameters.len() != 1
        || player.value_type != ValueType::Player
        || color_capture.tag != *capture_tag
        || color_capture.kind != CaptureKind::ControllerAtCreation
        || color_capture.value_type != ValueType::Player
        || *captured_controller != *player
        || !inputs.is_empty()
        || *chooser != *player
        || chosen_options != options
        || action_inputs.len() != 4
        || *recipient != *player
        || *action_color != *color
        || *action_amount != *amount
        || *action_expiry != *expiry
        || *expiry_tag != i64::from(vizier_rules::ResourceLifetime::Turn.tag())
        || !face.type_line.card_types.contains(&land)
        || program.required_capabilities
            != std::collections::BTreeSet::from([
                vizier_rules::Capability::CandidateSelection,
                vizier_rules::Capability::PlayerDecision,
                vizier_rules::Capability::CoreAction(ActionKind::ProduceColoredMana),
            ])
    {
        return Err(invalid_shape());
    }
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(super::super::fragments::object_subject(
        catalog, face, false,
    ));
    output.text(
        " is turned face up, add two mana of any one color. Until end of turn, you don't lose this mana as steps and phases end.",
    );
    Ok(output.finish())
}

fn invalid(shape: &'static str) -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(shape)
}
