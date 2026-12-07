//! Player-attached trigger text is recovered from validated trigger and IR shapes.
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, DefinitionCatalog, TriggerCapture, TriggerControllerScope, TriggerEventKind,
    TriggerStep, TriggerSubject, attached_player_trigger_programs,
};
use vizier_rules::{ActionKind, Operation, Program, ProgramKind, Register, ValueType};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("player-attached Aura trigger")
}

fn resolution<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
    subject: TriggerSubject,
    step: Option<TriggerStep>,
    captures: &[TriggerCapture],
) -> Result<&'a Program, RulesTextErrorKind> {
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.subject != subject
        || trigger.event
            != if step.is_some() {
                TriggerEventKind::StepOrPhase
            } else {
                TriggerEventKind::AttackersDeclared
            }
        || trigger.step != step
        || trigger.captures != captures
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || !trigger.additional_events.is_empty()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || !ability
            .traits
            .contains(&crate::AbilityTrait::UsesAttachedObject)
    {
        return Err(invalid());
    }
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)
}

pub(super) fn render_end_step_draws(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution(
        catalog,
        ability,
        TriggerSubject::AttachedObject,
        Some(TriggerStep::End),
        &[],
    )?;
    if *program != attached_player_trigger_programs::each_draws_program() {
        return Err(invalid());
    }
    Ok(text(
        "At the beginning of enchanted opponent's end step, you and that player each draw a card.",
    ))
}

pub(super) fn render_attack_sacrifice(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution(
        catalog,
        ability,
        TriggerSubject::AttacksAttachedOrSourcePlayer,
        None,
        &[],
    )?;
    let source = Register::new(0, ValueType::Target);
    if program.kind != ProgramKind::TriggerResolution
        || program.parameters != [source]
        || !program.captures.is_empty()
        || program.operations
            != [
                Operation::ValidateTarget {
                    target: source,
                    target_spec: vizier_rules::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC,
                },
                Operation::ApplyAction {
                    kind: ActionKind::SacrificeObject,
                    inputs: vec![source],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ]
    {
        return Err(invalid());
    }
    Ok(text(
        "When you attack enchanted opponent or a planeswalker they control or when they attack you or a planeswalker you control, sacrifice this Aura.",
    ))
}

pub(super) fn render_attack_life_draw_gain(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution(
        catalog,
        ability,
        TriggerSubject::AttacksAttachedPlayer,
        None,
        &[TriggerCapture::DefendingPlayer],
    )?;
    if *program != attached_player_trigger_programs::attached_player_life_draw_gain_program() {
        return Err(invalid());
    }
    Ok(text(
        "Whenever you attack enchanted player, that player loses 2 life. You draw a card and gain 2 life.",
    ))
}

pub(super) fn render_optional_attachment(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution(
        catalog,
        ability,
        TriggerSubject::PlayerAttacksSourceController,
        None,
        &[TriggerCapture::AttackingPlayer],
    )?;
    if *program != attached_player_trigger_programs::optional_attach_to_attacking_player_program() {
        return Err(invalid());
    }
    Ok(text(
        "Whenever a player attacks you, you may attach this Aura to that player.",
    ))
}

fn text(value: &str) -> Vec<RulesTextToken> {
    vec![RulesTextToken::Text(value.to_owned())]
}
