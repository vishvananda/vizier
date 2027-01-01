use vizier_rules::{ActionKind, ProposalKind, ValueType};

use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, DefinitionCatalog, NumberExpr, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerStep, TriggerSubject,
};

use super::super::decode::ProgramDecoder;
use super::super::fragments::{TokenBuilder, attached_subject};
use super::super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};

#[path = "trigger_attached_damage_actions_render.rs"]
mod damage_actions;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached event trigger",
        ))?;
    match (trigger.event, trigger.object_filter.as_ref()) {
        (TriggerEventKind::Damage, None) => render_life_gain(catalog, face, ability),
        (TriggerEventKind::Damage, Some(TargetPredicate::PermanentTypes(types)))
            if catalog
                .registries
                .card_types
                .id_for("Creature")
                .is_some_and(|creature| types == &[creature]) =>
        {
            damage_actions::render(catalog, face, ability)
        }
        (TriggerEventKind::Damage, Some(TargetPredicate::Player))
            if trigger.controller_scope == TriggerControllerScope::Any
                && trigger.captures == [crate::TriggerCapture::DefendingPlayer] =>
        {
            damage_actions::render(catalog, face, ability)
        }
        (TriggerEventKind::Damage, Some(TargetPredicate::Player)) => {
            render_backfire(catalog, face, ability)
        }
        (TriggerEventKind::Damage, Some(_)) => damage_actions::render(catalog, face, ability),
        (TriggerEventKind::PermanentTapped, Some(TargetPredicate::PermanentTypes(types))) => {
            render_tap_destroy(catalog, ability, types)
        }
        (TriggerEventKind::StepOrPhase, None) => render_sylvan_library(catalog, ability),
        _ => Err(RulesTextErrorKind::InvalidProgramShape(
            "attached event trigger kind",
        )),
    }
}

pub(super) fn render_attached_destroy(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let valid_shape = match trigger.event {
        TriggerEventKind::Damage => {
            trigger.additional_events.is_empty() && trigger.object_filter.is_none()
        }
        TriggerEventKind::PermanentTapped => {
            trigger.additional_events == [TriggerEventKind::Damage]
                && trigger.object_filter.is_none()
        }
        TriggerEventKind::CountersPlaced(_)
        | TriggerEventKind::AnyCountersPlaced
        | TriggerEventKind::CounterPlaced(_)
        | TriggerEventKind::LastCounterRemoved(_)
        | TriggerEventKind::CounterRemoved(_)
        | TriggerEventKind::CountersRemoved(_)
        | TriggerEventKind::AnyCountersRemoved
        | TriggerEventKind::ZoneChange
        | TriggerEventKind::SpellCast
        | TriggerEventKind::AbilityActivated
        | TriggerEventKind::StepOrPhase
        | TriggerEventKind::StateTrigger
        | TriggerEventKind::CombatBlock
        | TriggerEventKind::LandPlayed
        | TriggerEventKind::AttackersDeclared
        | TriggerEventKind::AttackerUnblocked
        | TriggerEventKind::BecomesBlocking
        | TriggerEventKind::BecomesBlocked
        | TriggerEventKind::BecomesUntapped
        | TriggerEventKind::ControllerChanged
        | TriggerEventKind::LifeChange
        | TriggerEventKind::BecomesTarget
        | TriggerEventKind::BecomesPlotted
        | TriggerEventKind::ClassLevel(_)
        | TriggerEventKind::BecomesMonstrous
        | TriggerEventKind::DrawCard
        | TriggerEventKind::ExertedAsAttacker
        | TriggerEventKind::CreatureBlocks
        | TriggerEventKind::SpellCopied
        | TriggerEventKind::LifeGain
        | TriggerEventKind::EnlistedAsAttacker
        | TriggerEventKind::SagaChapter(_)
        | TriggerEventKind::FinalChapterTriggered
        | TriggerEventKind::DungeonRoomEntered(_)
        | TriggerEventKind::PlayerAction(_)
        | TriggerEventKind::EvidenceCollected
        | TriggerEventKind::DayNightChanged
        | TriggerEventKind::FinishVoting
        | TriggerEventKind::Reflexive
        | TriggerEventKind::MiracleRevealed
        | TriggerEventKind::RoomFullyUnlocked
        | TriggerEventKind::RoomDoorUnlocked
        | TriggerEventKind::TurnsFaceUp
        | TriggerEventKind::Transforms
        | TriggerEventKind::PhasesIn
        | TriggerEventKind::PhasesOut
        | TriggerEventKind::Mutates
        | TriggerEventKind::Specializes
        | TriggerEventKind::AttractionVisited
        | TriggerEventKind::ObjectAct(_) => false,
    };
    if !valid_shape
        || !super::super::trigger_destroy_damage_render::unqualified_attachment_axes(ability)
        || ability.kind != crate::AbilityKind::Triggered
        || trigger.subject != TriggerSubject::DamageRecipientAttachedObject
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached creature destruction trigger axes",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached creature destruction resolution",
        ))?;
    if *program != crate::attached_destroy_damage_program::destroy_subject() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured event subject destruction",
        ));
    }

    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(attached_subject(catalog, face, false)?);
    if trigger.event == TriggerEventKind::Damage {
        output.text(" is dealt damage, destroy it.");
    } else {
        output.text(" becomes tapped or is dealt damage, destroy it.");
    }
    Ok(output.finish())
}

pub(super) fn render_new_attached_contract(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    match catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .map(|mechanic| mechanic.external_id.as_str())
    {
        Some("trigger.attached_object_event_destroy") => {
            render_attached_destroy(catalog, face, ability)
        }
        Some("trigger.attached_land_tap_damage_reattach") => {
            render_tap_destroy_damage_reattach(catalog, face, ability)
        }
        _ => Err(RulesTextErrorKind::InvalidProgramShape(
            "attached event contract",
        )),
    }
}

pub(super) fn render_tap_destroy_damage_reattach(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let land = catalog.registries.card_types.id_for("Land").ok_or(
        RulesTextErrorKind::InvalidProgramShape("land card type registry"),
    )?;
    if !super::super::trigger_destroy_damage_render::unqualified_attachment_axes(ability)
        || ability.kind != crate::AbilityKind::Triggered
        || trigger.event != TriggerEventKind::PermanentTapped
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.object_filter != Some(TargetPredicate::PermanentTypes(vec![land]))
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached land tap and reassignment axes",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached land resolution",
        ))?;
    let amount = crate::attached_destroy_damage_program::decode(program, true).ok_or(
        RulesTextErrorKind::InvalidProgramShape("ordered attached destruction, damage and choice"),
    )?;
    let mut output = TokenBuilder::default();
    output.text("When enchanted land becomes tapped, destroy it and this Aura deals ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(amount),
        style: NumberStyle::Digits,
    }));
    output.text(" damage to that land's controller. That player attaches this Aura to a land of their choice.");
    Ok(output.finish())
}

fn render_sylvan_library(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Draw)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.object_filter.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "Sylvan Library draw-step trigger axes",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "Sylvan Library resolution",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let [player, draw_count, choose_count, life_cost] =
        decoder.action(ActionKind::ThisTurnDrawnCardsLifeSettlement)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "Sylvan Library action operands",
        ));
    };
    decoder.require_player_parameter(*player)?;
    if decoder.number(*draw_count)? != NumberExpr::Constant(2)
        || decoder.number(*choose_count)? != NumberExpr::Constant(2)
        || decoder.number(*life_cost)? != NumberExpr::Constant(4)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "Sylvan Library action constants",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your draw step, you may draw two additional cards. ");
    output.text(
        "If you do, choose two cards in your hand drawn this turn. For each of those cards, pay 4 life or put the card on top of your library.",
    );
    Ok(output.finish())
}

fn render_life_gain(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if !valid_damage_axes(trigger, TriggerControllerScope::Any, None)
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached damage life-gain trigger axes",
        ));
    }
    validate_proposal(catalog, ability, ProposalKind::LifeChange)?;
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(attached_subject(catalog, face, false)?);
    output.text(" deals damage, you gain that much life.");
    Ok(output.finish())
}

fn render_backfire(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if !valid_damage_axes(
        trigger,
        TriggerControllerScope::SourceController,
        Some(&TargetPredicate::Player),
    ) || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached damage backfire trigger axes",
        ));
    }
    validate_proposal(catalog, ability, ProposalKind::Damage)?;
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(attached_subject(catalog, face, false)?);
    output.text(
        " deals damage to you, this Aura deals that much damage to that creature's controller.",
    );
    Ok(output.finish())
}

fn render_tap_destroy(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    types: &[crate::CardTypeId],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let land = catalog.registries.card_types.id_for("Land").ok_or(
        RulesTextErrorKind::InvalidProgramShape("land card type registry"),
    )?;
    let trigger = trigger(ability)?;
    if trigger.event != TriggerEventKind::PermanentTapped
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.controller_scope != TriggerControllerScope::Any
        || types != [land]
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached tap destruction trigger axes",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached tap destruction resolution",
        ))?;
    ProgramDecoder::new(program)?.require_action(ActionKind::DestroyObject)?;
    let mut output = TokenBuilder::default();
    output.text("When enchanted land becomes tapped, destroy it.");
    Ok(output.finish())
}

fn trigger(ability: &AbilityDefinition) -> Result<&crate::TriggerDefinition, RulesTextErrorKind> {
    ability
        .trigger
        .as_deref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached event trigger",
        ))
}

fn valid_damage_axes(
    trigger: &crate::TriggerDefinition,
    controller_scope: TriggerControllerScope,
    object_filter: Option<&TargetPredicate>,
) -> bool {
    trigger.event == TriggerEventKind::Damage
        && trigger.subject == TriggerSubject::AttachedObject
        && trigger.controller_scope == controller_scope
        && trigger.object_filter.as_ref() == object_filter
        && trigger.additional_events.is_empty()
        && trigger.step.is_none()
        && trigger.source_tap_condition == crate::SourceTapCondition::Any
        && trigger.activation_cost_filter == crate::TriggerActivationCostFilter::Any
        && trigger.activation_kind_filter == crate::TriggerActivationKindFilter::Any
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && !trigger.exclude_source
        && trigger.captures.is_empty()
        && trigger.observation_condition.is_none()
}

fn validate_proposal(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    kind: ProposalKind,
) -> Result<(), RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached damage resolution program",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let [player, amount] = decoder.proposal(kind)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached damage proposal operands",
        ));
    };
    if player.value_type != ValueType::Player
        || amount.value_type != ValueType::Int
        || decoder.number(*amount)? != NumberExpr::Variable(crate::NumberVariable::ChosenX)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached damage proposal types",
        ));
    }
    Ok(())
}
