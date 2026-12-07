//! Exact recipient and embedded ability binding for a created emblem.

use oracle_ir_grammar::model::ir;

use super::{Lowered, single_announced_target, single_operation, unannounced};
use crate::{
    AbilityAst, AbilityZone, ActivationSpec, EffectSpec, TargetSpecPredicate,
    TriggerControllerScope, TriggerEffect, TriggerEventKind, TriggerPlayer, TriggerSubject,
};

pub(super) fn activated(
    activation: &ActivationSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{ObjectFilter, PlayerRef, PlayerSet, TargetKind};

    let target = single_announced_target(announcement)?;
    if target.kind != TargetKind::Player
        || !matches!(target.filter, ObjectFilter::Any)
        || !matches!(
            target.players,
            Some(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
        )
    {
        return None;
    }
    let ir::Operation::CreateEmblem {
        actor: PlayerSet::One(PlayerRef::Target { slot, index }),
        abilities,
    } = single_operation(body)?
    else {
        return None;
    };
    if slot.0 != 0 || *index != 0 {
        return None;
    }
    let [ability] = abilities.as_slice() else {
        return None;
    };
    let embedded = draw_life_loss(ability)?;
    Some((
        crate::ability_spec::activated_effects(
            activation.clone(),
            vec![crate::ability_spec::one(
                TargetSpecPredicate::OpponentPlayer,
            )],
            vec![EffectSpec::EmblemCreation {
                abilities: vec![embedded],
            }],
            None,
        ),
        "activated.create_emblem",
        "emblem.create_for_target_opponent",
    ))
}

fn draw_life_loss(ability: &ir::Ability) -> Option<AbilityAst> {
    use ir::{EventSpec, Expr, PlayerEvent, PlayerRef, PlayerSet, TriggerLimits};

    let ir::Ability::Triggered {
        event:
            EventSpec::Player {
                event: PlayerEvent::Draws,
                players: PlayerSet::All,
                objects: None,
            },
        intervening_if: None,
        limits: TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    if !unannounced(announcement) {
        return None;
    }
    let ir::Operation::LoseLife {
        players: PlayerSet::One(PlayerRef::AbilityController),
        amount: Expr::Constant(amount),
    } = single_operation(body)?
    else {
        return None;
    };
    if !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(amount) {
        return None;
    }
    Some(AbilityAst::TriggeredEffects {
        trigger: Box::new(crate::compiler_class::trigger(
            TriggerEventKind::DrawCard,
            TriggerControllerScope::Any,
            TriggerSubject::Any,
        )),
        active_zones: vec![AbilityZone::Command],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::LoseLife {
                player: TriggerPlayer::AbilityController,
                amount: *amount,
            },
        }],
        duration: None,
    })
}
