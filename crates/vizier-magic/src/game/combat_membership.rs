//! Maintain combat membership after changes to current characteristics.

use std::collections::BTreeSet;

use smallvec::SmallVec;

use super::EngineFault;
use crate::state::{
    CharacteristicRules, GameInstanceId, MagicEventKind, MagicState, ObjectRole, RuleTag,
};

pub(super) const COMBAT_MEMBERSHIP_RULE: RuleTag = RuleTag(506_004);

pub(super) fn affected_games(
    state: &MagicState,
    events: &[MagicEventKind],
) -> SmallVec<[GameInstanceId; 2]> {
    let mut games = SmallVec::<[GameInstanceId; 2]>::new();
    let mut push = |game: GameInstanceId| {
        if !games.contains(&game) {
            games.push(game);
        }
    };
    for event in events {
        let game = match event {
            MagicEventKind::ZoneChanged(batch)
            | MagicEventKind::CardsDrawn { cards: batch, .. } => {
                for transition in &batch.transitions {
                    for successor in &transition.successors {
                        push(successor.object.game);
                    }
                }
                Some(batch.game)
            }
            MagicEventKind::ObjectCreated { object, .. } => Some(object.game),
            MagicEventKind::PermanentChanged { object, .. }
            | MagicEventKind::CopyStateChanged { object, .. }
            | MagicEventKind::FaceStateChanged { object, .. }
            | MagicEventKind::ObjectCounterChanged { object, .. }
            | MagicEventKind::ObjectDesignationsChanged { object, .. }
            | MagicEventKind::RoomDoorsUnlocked { room: object, .. } => {
                state.objects().get(*object).map(|object| object.game)
            }
            MagicEventKind::CardSpecialized(change) => {
                state.objects().get(change.object).map(|object| object.game)
            }
            MagicEventKind::EffectCreated(effect)
            | MagicEventKind::EffectRemoved { before: effect, .. }
            | MagicEventKind::RegenerationShieldUsed { before: effect, .. }
            | MagicEventKind::EffectChanged { before: effect, .. } => Some(effect.game),
            MagicEventKind::RelationCreated(relation)
            | MagicEventKind::RelationRemoved {
                before: relation, ..
            } => Some(relation.game),
            MagicEventKind::TurnChanged { game, .. }
            | MagicEventKind::LifeChanged { game, .. }
            | MagicEventKind::PlayerCounterChanged { game, .. }
            | MagicEventKind::TeamCounterChanged { game, .. }
            | MagicEventKind::PlayerDesignationsChanged { game, .. } => Some(*game),
            _ => None,
        };
        if let Some(game) = game {
            push(game);
        }
    }
    if games.len() > 1 {
        games.sort_unstable();
    }
    games
}

pub(crate) fn mutations(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
    games: &[GameInstanceId],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut events = Vec::new();
    for game in games {
        let record = state
            .instances
            .record(*game)
            .ok_or(EngineFault::InvalidResolutionEffect)?;
        let crate::state::GameInstanceRecord::Live(instance) = record else {
            // Earlier events in this batch may have consumed the entire game.
            continue;
        };
        let instance = instance.state();
        for (flow, value) in instance.flows.iter() {
            let Some(before) = &value.combat else {
                continue;
            };
            let candidates = before
                .attackers
                .iter()
                .map(|value| (value.attacker, value.controller))
                .chain(
                    before
                        .blockers
                        .iter()
                        .map(|value| (value.blocker, value.controller)),
                )
                .collect::<BTreeSet<_>>();
            let static_free = !crate::state::verifying_memos()
                && state.has_static_free_battlefield(*game, pack.catalog(), rules);
            let creature_type = pack.creature_type();
            let mut removed = Vec::new();
            for (object, controller) in &candidates {
                let Some(obj_state) = state.objects().get(*object) else {
                    removed.push(*object);
                    continue;
                };
                let ObjectRole::Permanent(permanent) = &obj_state.role else {
                    removed.push(*object);
                    continue;
                };
                if permanent.phased_out {
                    removed.push(*object);
                    continue;
                }
                if static_free
                    && let Some(card) = obj_state.representation.card_like()
                    && card.copy.is_none()
                    && card.face.face_down.is_none()
                    && let Some(face) = pack.catalog().face(card.face.face)
                {
                    if permanent.base_controller != *controller
                        || !creature_type
                            .is_some_and(|creature| face.type_line.card_types.contains(&creature))
                    {
                        removed.push(*object);
                    }
                    continue;
                }
                let current =
                    crate::state::derive_characteristics(state, pack.catalog(), rules, *object)
                        .map_err(|_| EngineFault::Characteristics)?;
                if current.controller != Some(*controller)
                    || !creature_type
                        .is_some_and(|creature| current.type_line.card_types.contains(&creature))
                {
                    removed.push(*object);
                }
            }
            #[cfg(any(test, feature = "runtime-profiling"))]
            crate::state::profile::record_combat_membership(candidates.len(), removed.len());
            if !removed.is_empty() {
                let mut after = before.clone();
                for object in removed {
                    super::regeneration::remove_from_combat(&mut after, object);
                }
                events.push(MagicEventKind::CombatChanged {
                    game: *game,
                    flow,
                    before: Some(Box::new(before.clone())),
                    after: Some(Box::new(after)),
                });
            }
        }
    }
    Ok(events)
}
