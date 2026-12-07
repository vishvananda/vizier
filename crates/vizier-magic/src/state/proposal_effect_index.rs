use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

use vizier_rules::ProposalKind;

use super::{EffectId, EffectKind, EffectState, GameInstanceId, MagicState};

/// The index behind a shared pointer, as the characteristic index is: a
/// clone shares it, an incremental update copies it first.
#[derive(Debug, Default)]
pub(crate) struct ProposalEffectIndexCache {
    index: RefCell<Option<Arc<ProposalEffectIndex>>>,
}

#[cfg(test)]
impl ProposalEffectIndexCache {
    pub(super) fn is_populated(&self) -> bool {
        self.index.borrow().is_some()
    }
}

impl Clone for ProposalEffectIndexCache {
    fn clone(&self) -> Self {
        Self {
            index: RefCell::new(self.index.borrow().clone()),
        }
    }
}

impl PartialEq for ProposalEffectIndexCache {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for ProposalEffectIndexCache {}

#[derive(Debug, Clone, Default)]
struct ProposalEffectIndex {
    by_kind: BTreeMap<ProposalKind, Vec<EffectId>>,
}

impl MagicState {
    pub(crate) fn populate_proposal_effect_index(&self) {
        for (game, _) in self.instances.iter() {
            let index = ProposalEffectIndex::build(self, game);
            *self
                .instances
                .runtime(game)
                .expect("live game")
                .indexes
                .proposals
                .index
                .borrow_mut() = Some(Arc::new(index));
        }
    }

    pub(crate) fn proposal_effect_candidates(
        &self,
        game: GameInstanceId,
        kind: ProposalKind,
    ) -> Vec<EffectId> {
        let Some(runtime) = self.instances.runtime(game) else {
            return Vec::new();
        };
        let cache = &runtime.indexes.proposals;
        if cache.index.borrow().is_none() {
            *cache.index.borrow_mut() = Some(Arc::new(ProposalEffectIndex::build(self, game)));
        }
        cache
            .index
            .borrow()
            .as_ref()
            .and_then(|index| index.by_kind.get(&kind))
            .cloned()
            .unwrap_or_default()
    }

    pub(crate) fn proposal_effect_created(&mut self, effect: &EffectState) {
        if let Some(index) = self
            .instances
            .runtime_mut(effect.game)
            .and_then(|runtime| runtime.indexes.proposals.index.get_mut().as_mut())
            .map(Arc::make_mut)
        {
            index.add(effect);
        }
    }

    pub(crate) fn proposal_effect_removed(&mut self, effect: &EffectState) {
        if let Some(index) = self
            .instances
            .runtime_mut(effect.game)
            .and_then(|runtime| runtime.indexes.proposals.index.get_mut().as_mut())
            .map(Arc::make_mut)
        {
            index.remove(effect);
        }
    }

    pub(crate) fn proposal_effect_changed(&mut self, before: &EffectState, after: &EffectState) {
        self.proposal_effect_removed(before);
        self.proposal_effect_created(after);
    }

    #[cfg(any(test, feature = "performance-harness"))]
    pub(crate) fn invalidate_proposal_effect_index(&mut self) {
        for runtime in self.instances.runtimes_mut() {
            runtime.indexes.proposals.index.get_mut().take();
        }
    }

    pub(crate) fn invalidate_proposal_effect_index_in(&mut self, game: GameInstanceId) {
        if let Some(runtime) = self.instances.runtime_mut(game) {
            runtime.indexes.proposals.index.get_mut().take();
        }
    }
}

impl ProposalEffectIndex {
    fn build(state: &MagicState, game: GameInstanceId) -> Self {
        let mut index = Self::default();
        for (_, effect) in state.effects().in_game(game) {
            index.add(effect);
        }
        #[cfg(any(test, feature = "runtime-profiling"))]
        super::profile::record_proposal_index_build(state.effects().in_game(game).count());
        index
    }

    fn add(&mut self, effect: &EffectState) {
        let Some(kind) = proposal_kind(effect) else {
            return;
        };
        let effects = self.by_kind.entry(kind).or_default();
        if let Err(position) = effects.binary_search(&effect.id) {
            effects.insert(position, effect.id);
        }
    }

    fn remove(&mut self, effect: &EffectState) {
        let Some(kind) = proposal_kind(effect) else {
            return;
        };
        let Some(effects) = self.by_kind.get_mut(&kind) else {
            return;
        };
        if let Ok(position) = effects.binary_search(&effect.id) {
            effects.remove(position);
        }
        if effects.is_empty() {
            self.by_kind.remove(&kind);
        }
    }
}

fn proposal_kind(effect: &EffectState) -> Option<ProposalKind> {
    match &effect.kind {
        EffectKind::Replacement(effect) => Some(effect.proposal_kind),
        EffectKind::Prevention(effect) => Some(effect.proposal_kind),
        EffectKind::Continuous(_)
        | EffectKind::Query(_)
        | EffectKind::DelayedTrigger(_)
        | EffectKind::Scheduled(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use vizier_content_magic::ProgramId;
    use vizier_core::{DeterministicRng, MatchId, PlayerId};

    use super::*;
    use crate::state::{
        Duration, GameInt, MagicEventKind, ProposalError, ReplacementClassId, ReplacementEffect,
        RuleTag, RulesSource, Timestamp, ensure_event_proposal_resolved_checked,
    };

    #[test]
    fn checked_lookup_detects_an_omitted_candidate() {
        let match_id = MatchId([41; 16]);
        let rng = DeterministicRng::new(match_id, [42; 32], 0).snapshot();
        let mut state =
            MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).expect("state");
        let game = state.root_game;
        state
            .effects_mut()
            .insert_with(|id| EffectState {
                id,
                game,
                flow: None,
                source: RulesSource::Rule(RuleTag(41)),
                controller: None,
                created_at: Timestamp(1),
                duration: Duration::Permanent,
                program: ProgramId::from_index(0),
                kind: EffectKind::Replacement(ReplacementEffect {
                    proposal_kind: ProposalKind::LifeChange,
                    predicate: None,
                    priority: ReplacementClassId(1),
                    remaining: Some(GameInt::new(1)),
                }),
                captured: Vec::new(),
            })
            .expect("effect");
        assert_eq!(
            state
                .proposal_effect_candidates(game, ProposalKind::LifeChange)
                .len(),
            1
        );
        Arc::make_mut(
            state
                .instances
                .runtime_mut(game)
                .unwrap()
                .indexes
                .proposals
                .index
                .get_mut()
                .as_mut()
                .expect("built index"),
        )
        .by_kind
        .clear();
        let event = MagicEventKind::LifeChanged {
            game,
            player: PlayerId(1),
            before: GameInt::new(20),
            after: GameInt::new(19),
        };

        let error = ensure_event_proposal_resolved_checked(&state, &event, &BTreeSet::new())
            .expect_err("checked mode must reject the corrupt index");
        assert!(matches!(error, ProposalError::IndexMismatch { .. }));
    }
}
