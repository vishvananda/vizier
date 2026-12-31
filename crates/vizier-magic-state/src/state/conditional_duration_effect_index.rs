use std::cell::RefCell;
use std::sync::Arc;

use super::{EffectId, EffectKind, EffectState, GameInstanceId, MagicState};

#[derive(Debug, Default)]
enum ConditionalIndexSlot {
    #[default]
    Unpopulated,
    Empty,
    Populated(Arc<Vec<EffectId>>),
}

impl Clone for ConditionalIndexSlot {
    #[inline]
    fn clone(&self) -> Self {
        match self {
            Self::Unpopulated => Self::Unpopulated,
            Self::Empty => Self::Empty,
            Self::Populated(arc) => Self::Populated(Arc::clone(arc)),
        }
    }
}

impl ConditionalIndexSlot {
    #[inline]
    fn is_populated(&self) -> bool {
        !matches!(self, Self::Unpopulated)
    }

    #[inline]
    fn take(&mut self) {
        *self = Self::Unpopulated;
    }

    #[cfg(test)]
    fn as_mut(&mut self) -> Option<&mut Arc<Vec<EffectId>>> {
        match self {
            Self::Populated(arc) => Some(arc),
            Self::Unpopulated | Self::Empty => None,
        }
    }
}

/// The index behind a shared pointer, as the characteristic index is: a
/// clone shares it, an incremental update copies it first.
#[derive(Debug, Default)]
pub struct ConditionalDurationEffectIndexCache {
    index: RefCell<ConditionalIndexSlot>,
}

#[cfg(feature = "test-support")]
impl ConditionalDurationEffectIndexCache {
    #[inline]
    pub fn is_populated(&self) -> bool {
        self.index.borrow().is_populated()
    }
}

impl Clone for ConditionalDurationEffectIndexCache {
    #[inline]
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
            let slot = if runtime.effects.is_empty() {
                ConditionalIndexSlot::Empty
            } else {
                let built = build_index(self, runtime.state.id);
                if built.is_empty() {
                    ConditionalIndexSlot::Empty
                } else {
                    ConditionalIndexSlot::Populated(Arc::new(built))
                }
            };
            *runtime.indexes.conditional_durations.index.borrow_mut() = slot;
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
            if !cache.index.borrow().is_populated() {
                *cache.index.borrow_mut() = ConditionalIndexSlot::Empty;
            }
            #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
            super::profile::record_conditional_duration_candidates(0);
            return Vec::new();
        }
        if !matches!(&*cache.index.borrow(), ConditionalIndexSlot::Populated(_)) {
            let built = build_index(self, game);
            *cache.index.borrow_mut() = ConditionalIndexSlot::Populated(Arc::new(built));
        }
        let candidates = match &*cache.index.borrow() {
            ConditionalIndexSlot::Populated(index) => index.to_vec(),
            ConditionalIndexSlot::Empty | ConditionalIndexSlot::Unpopulated => Vec::new(),
        };
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        super::profile::record_conditional_duration_candidates(candidates.len());
        candidates
    }

    #[inline]
    pub fn conditional_duration_effect_created(&mut self, effect: &EffectState) {
        if let Some(runtime) = self.instances.runtime_mut(effect.game) {
            let slot = runtime.indexes.conditional_durations.index.get_mut();
            match slot {
                ConditionalIndexSlot::Unpopulated => {}
                ConditionalIndexSlot::Empty => {
                    if is_conditional(effect) {
                        *slot = ConditionalIndexSlot::Populated(Arc::new(vec![effect.id]));
                    }
                }
                ConditionalIndexSlot::Populated(index) => add(Arc::make_mut(index), effect),
            }
        }
    }

    #[inline]
    pub fn conditional_duration_effect_removed(&mut self, effect: &EffectState) {
        if let Some(runtime) = self.instances.runtime_mut(effect.game) {
            let slot = runtime.indexes.conditional_durations.index.get_mut();
            if let ConditionalIndexSlot::Populated(index) = slot {
                remove(Arc::make_mut(index), effect);
                if index.is_empty() {
                    *slot = ConditionalIndexSlot::Empty;
                }
            }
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
            match &*cached {
                ConditionalIndexSlot::Populated(actual) => **actual == expected,
                ConditionalIndexSlot::Empty => {
                    if !expected.is_empty() {
                        *cached = ConditionalIndexSlot::Populated(Arc::new(expected));
                    }
                    true
                }
                ConditionalIndexSlot::Unpopulated => {
                    *cached = if expected.is_empty() {
                        ConditionalIndexSlot::Empty
                    } else {
                        ConditionalIndexSlot::Populated(Arc::new(expected))
                    };
                    true
                }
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
