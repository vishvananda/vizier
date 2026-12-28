use std::cell::RefCell;
use std::sync::{Arc, LazyLock};

use super::{EffectId, EffectKind, EffectState, GameInstanceId, MagicState};

static EMPTY_CONDITIONAL_DURATION_INDEX: LazyLock<Arc<Vec<EffectId>>> =
    LazyLock::new(|| Arc::new(Vec::new()));

/// The index behind a shared pointer, as the characteristic index is: a
/// clone shares it, an incremental update copies it first.
#[derive(Debug, Default)]
pub struct ConditionalDurationEffectIndexCache {
    index: RefCell<Option<Arc<Vec<EffectId>>>>,
}

#[cfg(feature = "test-support")]
impl ConditionalDurationEffectIndexCache {
    #[inline]
    pub fn is_populated(&self) -> bool {
        self.index.borrow().is_some()
    }
}

impl Clone for ConditionalDurationEffectIndexCache {
    fn clone(&self) -> Self {
        Self {
            index: RefCell::new(self.index.borrow().clone()),
        }
    }
}

impl PartialEq for ConditionalDurationEffectIndexCache {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for ConditionalDurationEffectIndexCache {}

impl MagicState {
    pub fn populate_conditional_duration_effect_index(&self) {
        for runtime in self.instances.live_runtimes() {
            let index = if runtime.effects.is_empty() {
                Arc::clone(&EMPTY_CONDITIONAL_DURATION_INDEX)
            } else {
                Arc::new(build_index(self, runtime.state.id))
            };
            *runtime.indexes.conditional_durations.index.borrow_mut() = Some(index);
        }
    }

    pub fn conditional_duration_effect_candidates(&self, game: GameInstanceId) -> Vec<EffectId> {
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        super::profile::record_conditional_duration_query();
        let Some(runtime) = self.instances.runtime(game) else {
            return Vec::new();
        };
        let cache = &runtime.indexes.conditional_durations;
        if runtime.effects.is_empty() {
            if cache.index.borrow().is_none() {
                *cache.index.borrow_mut() = Some(Arc::clone(&EMPTY_CONDITIONAL_DURATION_INDEX));
            }
            #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
            super::profile::record_conditional_duration_candidates(0);
            return Vec::new();
        }
        if cache
            .index
            .borrow()
            .as_ref()
            .is_none_or(|index| Arc::ptr_eq(index, &EMPTY_CONDITIONAL_DURATION_INDEX))
        {
            *cache.index.borrow_mut() = Some(Arc::new(build_index(self, game)));
        }
        let candidates = cache
            .index
            .borrow()
            .as_ref()
            .map_or_else(Vec::new, |index| index.to_vec());
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        super::profile::record_conditional_duration_candidates(candidates.len());
        candidates
    }

    #[inline]
    pub fn conditional_duration_effect_created(&mut self, effect: &EffectState) {
        if let Some(index) = self.instances.runtime_mut(effect.game).and_then(|runtime| {
            runtime
                .indexes
                .conditional_durations
                .index
                .get_mut()
                .as_mut()
                .map(Arc::make_mut)
        }) {
            add(index, effect);
        }
    }

    #[inline]
    pub fn conditional_duration_effect_removed(&mut self, effect: &EffectState) {
        if let Some(index) = self.instances.runtime_mut(effect.game).and_then(|runtime| {
            runtime
                .indexes
                .conditional_durations
                .index
                .get_mut()
                .as_mut()
                .map(Arc::make_mut)
        }) {
            remove(index, effect);
        }
    }

    #[inline]
    pub fn conditional_duration_effect_changed(
        &mut self,
        before: &EffectState,
        after: &EffectState,
    ) {
        self.conditional_duration_effect_removed(before);
        self.conditional_duration_effect_created(after);
    }

    #[cfg(any(test, feature = "test-support"))]
    #[inline]
    pub fn invalidate_conditional_duration_effect_index(&mut self) {
        for runtime in self.instances.runtimes_mut() {
            runtime.indexes.conditional_durations.index.get_mut().take();
        }
    }

    #[inline]
    pub fn invalidate_conditional_duration_effect_index_in(&mut self, game: GameInstanceId) {
        if let Some(runtime) = self.instances.runtime_mut(game) {
            runtime.indexes.conditional_durations.index.get_mut().take();
        }
    }

    pub fn validate_conditional_duration_effect_index(&self) -> bool {
        self.instances.iter().all(|(game, _)| {
            let expected = build_index(self, game);
            let mut cached = self
                .instances
                .runtime(game)
                .expect("live game")
                .indexes
                .conditional_durations
                .index
                .borrow_mut();
            if let Some(actual) = cached.as_ref() {
                if Arc::ptr_eq(actual, &EMPTY_CONDITIONAL_DURATION_INDEX) && !expected.is_empty() {
                    *cached = Some(Arc::new(expected));
                    true
                } else {
                    **actual == expected
                }
            } else {
                *cached = Some(Arc::new(expected));
                true
            }
        })
    }
}

fn build_index(state: &MagicState, game: GameInstanceId) -> Vec<EffectId> {
    #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
    super::profile::record_conditional_duration_index_build(state.effects().in_game(game).count());
    state
        .effects()
        .in_game(game)
        .filter_map(|(id, effect)| is_conditional(effect).then_some(id))
        .collect()
}

fn is_conditional(effect: &EffectState) -> bool {
    if matches!(effect.duration, super::Duration::WhileSourceControlled(_)) {
        return true;
    }
    match &effect.kind {
        EffectKind::Continuous(effect) => !effect.duration_conditions.is_empty(),
        EffectKind::Replacement(effect) => {
            effect.predicate == Some(super::UNTAP_STEP_RESTRICTION_WHILE_COUNTER_PREDICATE)
        }
        _ => false,
    }
}

fn add(index: &mut Vec<EffectId>, effect: &EffectState) {
    if !is_conditional(effect) {
        return;
    }
    if let Err(position) = index.binary_search(&effect.id) {
        index.insert(position, effect.id);
    }
}

fn remove(index: &mut Vec<EffectId>, effect: &EffectState) {
    if !is_conditional(effect) {
        return;
    }
    if let Ok(position) = index.binary_search(&effect.id) {
        index.remove(position);
    }
}

#[cfg(test)]
mod tests {
    use vizier_content_magic::ProgramId;
    use vizier_core::{DeterministicRng, MatchId, PlayerId};

    use super::*;
    use crate::state::{
        AffectedSetPolicy, ContinuousEffect, Duration, RuleTag, RulesSource, Timestamp,
    };

    #[test]
    fn checked_validation_detects_an_omitted_conditional_effect() {
        let match_id = MatchId([51; 16]);
        let rng = DeterministicRng::new(match_id, [52; 32], 0).snapshot();
        let mut state =
            MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).expect("state");
        let game = state.root_game;
        state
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
                kind: EffectKind::Continuous(ContinuousEffect {
                    affected: AffectedSetPolicy::Locked(Vec::new()),
                    duration_conditions: vec![vizier_rules::DurationCondition::ObjectIsTapped {
                        object: vizier_rules::DurationObject::Source,
                    }],
                    parts: Vec::new(),
                }),
                captured: Vec::new(),
            })
            .expect("effect");
        assert_eq!(state.conditional_duration_effect_candidates(game).len(), 1);
        Arc::make_mut(
            state
                .instances
                .runtime_mut(game)
                .unwrap()
                .indexes
                .conditional_durations
                .index
                .get_mut()
                .as_mut()
                .expect("built index"),
        )
        .clear();

        assert!(!state.validate_conditional_duration_effect_index());
    }
}
