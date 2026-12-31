use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

use vizier_rules::ProposalKind;

use vizier_core::ObjectId;

use super::{
    EffectId, EffectKind, EffectState, GameInstanceId, MagicState, ObjectReference,
    PLAY_GRANTED_CARD, RuleTag, TypedValue,
};

#[derive(Debug, Default)]
enum ProposalIndexSlot {
    #[default]
    Unpopulated,
    Empty,
    Populated(Arc<ProposalEffectIndex>),
}

impl Clone for ProposalIndexSlot {
    #[inline]
    fn clone(&self) -> Self {
        match self {
            Self::Unpopulated => Self::Unpopulated,
            Self::Empty => Self::Empty,
            Self::Populated(arc) => Self::Populated(Arc::clone(arc)),
        }
    }
}

impl ProposalIndexSlot {
    #[inline]
    fn is_populated(&self) -> bool {
        !matches!(self, Self::Unpopulated)
    }

    #[inline]
    fn take(&mut self) {
        *self = Self::Unpopulated;
    }

    #[cfg(test)]
    fn as_mut(&mut self) -> Option<&mut Arc<ProposalEffectIndex>> {
        match self {
            Self::Populated(arc) => Some(arc),
            Self::Unpopulated | Self::Empty => None,
        }
    }
}

/// The index behind a shared pointer, as the characteristic index is: a
/// clone shares it, an incremental update copies it first.
#[derive(Debug, Default)]
pub struct ProposalEffectIndexCache {
    index: RefCell<ProposalIndexSlot>,
}

#[cfg(feature = "test-support")]
impl ProposalEffectIndexCache {
    #[inline]
    pub fn is_populated(&self) -> bool {
        self.index.borrow().is_populated()
    }
}

impl Clone for ProposalEffectIndexCache {
    #[inline]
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

// Both subscriptions follow the same retained effect lifecycle. Eligibility
// such as flow and duration is evaluated at the observation boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Subscription {
    Proposal(ProposalKind),
    Delayed(RuleTag),
    /// A query effect, by the tag that its reader asks for.
    Rule(RuleTag),
    /// A permission to play one card, by that card. A zone change drops the
    /// index, so a card that moved is not found under its old identity.
    Granted(ObjectId),
}

#[derive(Debug, Clone, Default)]
struct ProposalEffectIndex {
    by_kind: BTreeMap<Subscription, Vec<EffectId>>,
}

impl MagicState {
    pub fn populate_proposal_effect_index(&self) {
        for runtime in self.instances.live_runtimes() {
            let slot = if runtime.effects.is_empty() {
                ProposalIndexSlot::Empty
            } else {
                let built = ProposalEffectIndex::build(self, runtime.state.id);
                if built.by_kind.is_empty() {
                    ProposalIndexSlot::Empty
                } else {
                    ProposalIndexSlot::Populated(Arc::new(built))
                }
            };
            *runtime.indexes.proposals.index.borrow_mut() = slot;
        }
    }

    #[inline]
    pub fn proposal_effect_candidates(
        &self,
        game: GameInstanceId,
        kind: ProposalKind,
    ) -> Vec<EffectId> {
        self.subscribers(game, Subscription::Proposal(kind))
    }

    #[inline]
    pub fn delayed_trigger_candidates(&self, game: GameInstanceId, kind: RuleTag) -> Vec<EffectId> {
        self.subscribers(game, Subscription::Delayed(kind))
    }

    /// The query effects of one tag.
    #[inline]
    pub fn rule_effect_candidates(&self, game: GameInstanceId, tag: RuleTag) -> Vec<EffectId> {
        self.subscribers(game, Subscription::Rule(tag))
    }

    /// The permissions that name one card.
    #[inline]
    pub fn granted_effect_candidates(&self, game: GameInstanceId, card: ObjectId) -> Vec<EffectId> {
        self.subscribers(game, Subscription::Granted(card))
    }

    fn subscribers(&self, game: GameInstanceId, kind: Subscription) -> Vec<EffectId> {
        let Some(runtime) = self.instances.runtime(game) else {
            return Vec::new();
        };
        let cache = &runtime.indexes.proposals;
        if runtime.effects.is_empty() {
            if !cache.index.borrow().is_populated() {
                *cache.index.borrow_mut() = ProposalIndexSlot::Empty;
            }
            return Vec::new();
        }
        if !matches!(&*cache.index.borrow(), ProposalIndexSlot::Populated(_)) {
            let built = ProposalEffectIndex::build(self, game);
            *cache.index.borrow_mut() = ProposalIndexSlot::Populated(Arc::new(built));
        }
        match &*cache.index.borrow() {
            ProposalIndexSlot::Populated(index) => {
                index.by_kind.get(&kind).cloned().unwrap_or_default()
            }
            ProposalIndexSlot::Empty | ProposalIndexSlot::Unpopulated => Vec::new(),
        }
    }

    #[inline]
    pub fn proposal_effect_created(&mut self, effect: &EffectState) {
        if let Some(runtime) = self.instances.runtime_mut(effect.game) {
            let slot = runtime.indexes.proposals.index.get_mut();
            match slot {
                ProposalIndexSlot::Unpopulated => {}
                ProposalIndexSlot::Empty => {
                    if subscription(effect).is_some() {
                        let mut index = ProposalEffectIndex::default();
                        index.add(effect);
                        *slot = ProposalIndexSlot::Populated(Arc::new(index));
                    }
                }
                ProposalIndexSlot::Populated(index) => Arc::make_mut(index).add(effect),
            }
        }
    }

    #[inline]
    pub fn proposal_effect_removed(&mut self, effect: &EffectState) {
        if let Some(runtime) = self.instances.runtime_mut(effect.game) {
            let slot = runtime.indexes.proposals.index.get_mut();
            if let ProposalIndexSlot::Populated(index) = slot {
                let inner = Arc::make_mut(index);
                inner.remove(effect);
                if inner.by_kind.is_empty() {
                    *slot = ProposalIndexSlot::Empty;
                }
            }
        }
    }

    #[inline]
    pub fn proposal_effect_changed(&mut self, before: &EffectState, after: &EffectState) {
        self.proposal_effect_removed(before);
        self.proposal_effect_created(after);
    }

    #[cfg(any(test, feature = "performance-harness", feature = "test-support"))]
    #[inline]
    pub fn invalidate_proposal_effect_index(&mut self) {
        for runtime in self.instances.runtimes_mut() {
            runtime.indexes.proposals.index.get_mut().take();
        }
    }

    #[inline]
    pub fn invalidate_proposal_effect_index_in(&mut self, game: GameInstanceId) {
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
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        super::profile::record_proposal_index_build(state.effects().in_game(game).count());
        index
    }

    fn add(&mut self, effect: &EffectState) {
        let Some(kind) = subscription(effect) else {
            return;
        };
        let effects = self.by_kind.entry(kind).or_default();
        if let Err(position) = effects.binary_search(&effect.id) {
            effects.insert(position, effect.id);
        }
    }

    fn remove(&mut self, effect: &EffectState) {
        let Some(kind) = subscription(effect) else {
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

fn subscription(effect: &EffectState) -> Option<Subscription> {
    match &effect.kind {
        EffectKind::DelayedTrigger(trigger) => Some(Subscription::Delayed(trigger.event_kind)),
        EffectKind::Replacement(effect) => Some(Subscription::Proposal(effect.proposal_kind)),
        EffectKind::Prevention(effect) => Some(Subscription::Proposal(effect.proposal_kind)),
        EffectKind::Query(rule) => Some(match effect.captured.first() {
            Some(TypedValue::Object(ObjectReference::Live(card)))
                if rule.query == PLAY_GRANTED_CARD =>
            {
                Subscription::Granted(*card)
            }
            Some(_) | None => Subscription::Rule(rule.query),
        }),
        EffectKind::Continuous(_) | EffectKind::Scheduled(_) => None,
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
