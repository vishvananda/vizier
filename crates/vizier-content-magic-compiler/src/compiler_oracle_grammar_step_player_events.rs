//! Bind turn boundaries independently of their ordered player effects.

use oracle_ir_grammar::model::ir;

use crate::ability_spec::{step_trigger_spec, trigger_ast};
use crate::{
    EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, SourceTapCondition,
    TriggerControllerScope, TriggerEffect, TriggerPlayer, TriggerSpec, TriggerStep,
};

use super::{Lowered, Source, mana, player_events, unannounced};

pub(super) fn lower(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    if !unannounced(announcement) || source.label.is_some() || body.instructions.is_empty() {
        return None;
    }
    let trigger = boundary_trigger(event)?;
    let effects = body
        .instructions
        .iter()
        .map(|instruction| match instruction {
            ir::Instruction::Effect { operation, .. } => effect(operation),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some((
        trigger_ast(trigger, effects),
        "trigger.step_player_effects",
        "trigger.step_player_effects",
    ))
}

pub(super) fn boundary_trigger(event: &ir::EventSpec) -> Option<TriggerSpec> {
    use ir::{EventSpec, PlayerRef, PlayerSet, TurnPoint};
    let EventSpec::Turn { players, point } = event else {
        return None;
    };
    let scope = match players {
        PlayerSet::All => TriggerControllerScope::Any,
        PlayerSet::One(PlayerRef::AbilityController) => TriggerControllerScope::SourceController,
        PlayerSet::OpponentsOf(PlayerRef::AbilityController) => {
            TriggerControllerScope::OpponentOfSourceController
        }
        _ => return None,
    };
    let step = match point {
        TurnPoint::UpkeepBegins => TriggerStep::Upkeep,
        TurnPoint::DrawStepBegins => TriggerStep::Draw,
        TurnPoint::FirstMainPhaseBegins => TriggerStep::FirstMainPhase,
        TurnPoint::CombatBegins => TriggerStep::BeginningOfCombat,
        TurnPoint::CombatEnds => TriggerStep::EndOfCombat,
        TurnPoint::EndStepBegins => TriggerStep::End,
        TurnPoint::MainPhaseBegins
        | TurnPoint::SecondMainPhaseBegins
        | TurnPoint::PostcombatMainPhaseBegins
        | TurnPoint::CleanupStepBegins
        | TurnPoint::DeclareAttackersStepBegins
        | TurnPoint::ExtraTurnBegins => return None,
    };
    Some(step_trigger_spec(step, scope, SourceTapCondition::Any))
}

fn effect(operation: &ir::Operation) -> Option<EffectSpec> {
    player_effect(
        operation,
        EffectRecipient::AbilityController,
        TriggerPlayer::AbilityController,
    )
    .or_else(|| {
        player_effect(
            operation,
            EffectRecipient::ActivePlayer,
            TriggerPlayer::ActivePlayer,
        )
    })
    .or_else(|| player_events::group_life_loss(operation))
    .or_else(|| mana_effect(operation))
}

fn player_effect(
    operation: &ir::Operation,
    recipient: EffectRecipient,
    player: TriggerPlayer,
) -> Option<EffectSpec> {
    match player_events::fixed_effect(operation, recipient)? {
        EffectSpec::Primitive(EffectPrimitive::Draw {
            count: NumberExpr::Constant(count),
            ..
        }) => Some(EffectSpec::TriggerPlayerDraw {
            player,
            count: u32::try_from(count).ok()?,
        }),
        EffectSpec::Primitive(EffectPrimitive::LifeGain {
            amount: NumberExpr::Constant(amount),
            ..
        }) => Some(EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::GainLife { player, amount },
        }),
        EffectSpec::LoseLife {
            amount: NumberExpr::Constant(amount),
            ..
        } => Some(EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::LoseLife { player, amount },
        }),
        _ => None,
    }
}

fn mana_effect(operation: &ir::Operation) -> Option<EffectSpec> {
    use ir::{Expr, Operation, PlayerRef, PlayerSet};
    let Operation::AddMana {
        players: PlayerSet::One(player),
        mana: production,
        restriction: None,
    } = operation
    else {
        return None;
    };
    let (recipient, player) = match player {
        PlayerRef::AbilityController => (
            crate::ResourceRecipient::AbilityController,
            TriggerPlayer::AbilityController,
        ),
        PlayerRef::EventSubject => (
            crate::ResourceRecipient::ActivePlayer,
            TriggerPlayer::ActivePlayer,
        ),
        _ => return None,
    };
    let (color, amount) = mana::measured_color(production)?;
    if let Expr::Constant(amount) = amount {
        return Some(EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::AddMana {
                player,
                color,
                amount: u32::from(super::spell_program::bounded_count(*amount)?),
            },
        });
    }
    let counter = mana::source_counter_measure(amount)?;
    Some(EffectSpec::Primitive(EffectPrimitive::ProduceResources {
        choices: vec![vec![color]],
        recipient,
        stored_kind: None,
        dynamic_count: Some(crate::ResolutionNumberExpression::SourceCounterCount { counter }),
        validation: false,
    }))
}
