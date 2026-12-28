//! The armed created watchers of one game (rule 603.7), by the ability that
//! each one watches with. The event of a watcher is a fact of its ability and
//! the state holds no catalog, so a reader asks each armed ability once and
//! takes only the watchers of the abilities that observe its event.
//!
//! Work: a read costs the armed abilities and the watchers that it returns,
//! not the effects of the game. A build is one pass of the effects. Created,
//! changed and removed effects update the index. A zone move or a rollback
//! drops it, as for the other effect indexes, and the next read builds it.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use vizier_content_magic::AbilityDefId;

use super::{EffectId, EffectKind, EffectState, GameInstanceId, MagicState, RuleTag};

/// A created trigger that fires for each event while it lasts (rule 603.7b).
pub const CREATED_WATCH_SCHEDULE: RuleTag = RuleTag(603_031);
/// A created trigger that fires for the next such event only (rule 603.7b).
pub const CREATED_NEXT_SCHEDULE: RuleTag = RuleTag(603_032);

type Watchers = BTreeMap<AbilityDefId, BTreeSet<EffectId>>;

/// The index behind a shared pointer, as the other effect indexes are: a
/// clone shares it, an incremental update copies it first.
#[derive(Debug, Default)]
pub struct CreatedWatcherIndexCache {
    index: RefCell<Option<Arc<Watchers>>>,
}

impl Clone for CreatedWatcherIndexCache {
    fn clone(&self) -> Self {
        Self {
            index: RefCell::new(self.index.borrow().clone()),
        }
    }
}

impl PartialEq for CreatedWatcherIndexCache {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for CreatedWatcherIndexCache {}

impl MagicState {
    /// The created watchers of `game` whose ability `observes` accepts, in
    /// effect order.
    pub fn created_watcher_candidates<E>(
        &self,
        game: GameInstanceId,
        mut observes: impl FnMut(AbilityDefId) -> Result<bool, E>,
    ) -> Result<Vec<EffectId>, E> {
        if self.effects().is_empty() {
            return Ok(Vec::new());
        }
        let Some(runtime) = self.instances.runtime(game) else {
            return Ok(Vec::new());
        };
        let index = Arc::clone(
            runtime
                .indexes
                .created_watchers
                .index
                .borrow_mut()
                .get_or_insert_with(|| Arc::new(build_index(self, game))),
        );
        let mut found = Vec::new();
        for (ability, effects) in index.iter() {
            if observes(*ability)? {
                found.extend(effects.iter().copied());
            }
        }
        found.sort_unstable();
        Ok(found)
    }

    #[inline]
    pub fn created_watcher_effect_created(&mut self, effect: &EffectState) {
        let Some(ability) = watching_ability(effect) else {
            return;
        };
        if let Some(index) = self.created_watchers_mut(effect.game) {
            index.entry(ability).or_default().insert(effect.id);
        }
    }

    #[inline]
    pub fn created_watcher_effect_removed(&mut self, effect: &EffectState) {
        let Some(ability) = watching_ability(effect) else {
            return;
        };
        if let Some(index) = self.created_watchers_mut(effect.game)
            && let Some(effects) = index.get_mut(&ability)
        {
            effects.remove(&effect.id);
            if effects.is_empty() {
                index.remove(&ability);
            }
        }
    }

    #[inline]
    pub fn created_watcher_effect_changed(&mut self, before: &EffectState, after: &EffectState) {
        self.created_watcher_effect_removed(before);
        self.created_watcher_effect_created(after);
    }

    fn created_watchers_mut(&mut self, game: GameInstanceId) -> Option<&mut Watchers> {
        self.instances.runtime_mut(game).and_then(|runtime| {
            runtime
                .indexes
                .created_watchers
                .index
                .get_mut()
                .as_mut()
                .map(Arc::make_mut)
        })
    }

    #[inline]
    pub fn invalidate_created_watcher_index_in(&mut self, game: GameInstanceId) {
        if let Some(runtime) = self.instances.runtime_mut(game) {
            runtime.indexes.created_watchers.index.get_mut().take();
        }
    }

    /// Whether each built index agrees with a pass of the effects.
    pub fn validate_created_watcher_index(&self) -> bool {
        self.instances.iter().all(|(game, _)| {
            let expected = build_index(self, game);
            let cached = self
                .instances
                .runtime(game)
                .expect("live game")
                .indexes
                .created_watchers
                .index
                .borrow();
            cached.as_ref().is_none_or(|actual| **actual == expected)
        })
    }
}

fn watching_ability(effect: &EffectState) -> Option<AbilityDefId> {
    match &effect.kind {
        EffectKind::DelayedTrigger(delayed)
            if delayed.event_kind == CREATED_WATCH_SCHEDULE
                || delayed.event_kind == CREATED_NEXT_SCHEDULE =>
        {
            Some(delayed.ability)
        }
        _ => None,
    }
}

fn build_index(state: &MagicState, game: GameInstanceId) -> Watchers {
    let mut index = Watchers::new();
    #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
    let mut scanned = 0;
    for (id, effect) in state.effects().in_game(game) {
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        {
            scanned += 1;
        }
        if let Some(ability) = watching_ability(effect) {
            index.entry(ability).or_default().insert(id);
        }
    }
    #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
    super::profile::record_created_watcher_index_build(scanned);
    index
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use vizier_content_magic::ProgramId;
    use vizier_core::{DeterministicRng, MatchId, PlayerId};

    use super::*;
    use crate::state::{
        AffectedSetPolicy, ContinuousEffect, DelayedTriggerEffect, Duration, RulesSource,
        SourceSnapshotPolicy, Timestamp,
    };

    fn insert(state: &mut MagicState, kind: EffectKind) -> EffectState {
        let game = state.root_game;
        let id = state
            .effects_mut()
            .insert_with(|id| EffectState {
                id,
                game,
                flow: None,
                source: RulesSource::Rule(RuleTag(51)),
                controller: Some(PlayerId(1)),
                created_at: Timestamp(1),
                duration: Duration::Permanent,
                program: ProgramId::from_index(0),
                kind,
                captured: Vec::new(),
            })
            .expect("effect");
        state.effects().get(id).expect("inserted").clone()
    }

    fn unrelated() -> EffectKind {
        EffectKind::Continuous(ContinuousEffect {
            affected: AffectedSetPolicy::Locked(Vec::new()),
            duration_conditions: Vec::new(),
            parts: Vec::new(),
        })
    }

    fn watcher(ability: u32) -> EffectKind {
        EffectKind::DelayedTrigger(DelayedTriggerEffect {
            event_kind: CREATED_WATCH_SCHEDULE,
            ability: AbilityDefId::from_index(ability),
            predicate: None,
            source_policy: SourceSnapshotPolicy::Live,
            cancellation_cost: None,
        })
    }

    #[test]
    fn a_read_takes_the_watchers_of_its_event_without_a_pass_of_the_effects() {
        let match_id = MatchId([61; 16]);
        let rng = DeterministicRng::new(match_id, [62; 32], 0).snapshot();
        let mut state =
            MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).expect("state");
        let game = state.root_game;
        for _ in 0..1_000 {
            insert(&mut state, unrelated());
        }
        let observed = insert(&mut state, watcher(1));
        insert(&mut state, watcher(2));
        let of_event = |ability| Ok::<_, Infallible>(ability == AbilityDefId::from_index(1));
        assert_eq!(
            state.created_watcher_candidates(game, of_event),
            Ok(vec![observed.id])
        );

        // Later effects update the built index; one event reads no effect.
        let added = insert(&mut state, watcher(1));
        state.created_watcher_effect_created(&added);
        let other = insert(&mut state, unrelated());
        state.created_watcher_effect_created(&other);
        crate::state::profile::begin_transition_counts();
        let mut asked = 0;
        let found = state.created_watcher_candidates(game, |ability| {
            asked += 1;
            of_event(ability)
        });
        let counts = crate::state::profile::finish_transition_counts();
        assert_eq!(found, Ok(vec![observed.id, added.id]));
        assert_eq!(asked, 2);
        assert_eq!(counts.created_watcher_index_effects_scanned, 0);
        assert!(state.validate_created_watcher_index());

        state.created_watcher_effect_removed(&observed);
        assert!(!state.validate_created_watcher_index());
    }
}
