//! Independently owned production state. Cloning here only clones a hypothesis.

use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

use vizier_core::{ActorId, CanonicalHasher, ClientCommandId, Hash256, ObjectId, PlayerId};

use crate::{
    AnalysisHandle, CommandOrigin, MagicCommandMeta, MagicEngine, MagicOutcome, MagicView,
    VisibleTerminal,
};

use super::{
    SimulationAction, SimulationActionKind, SimulationActions, SimulationDecision, SimulationError,
};
use crate::MagicState;
use crate::game::ManaLoopAssumption;
use crate::game::mana::ManaKindSet;
use crate::state::ManaKind;

/// Every mana kind, in the order a loop witness counts them.
pub const MANA_KINDS: [ManaKind; 6] = [
    ManaKind::White,
    ManaKind::Blue,
    ManaKind::Black,
    ManaKind::Red,
    ManaKind::Green,
    ManaKind::Colorless,
];

pub(super) const fn mana_kind_index(kind: ManaKind) -> usize {
    match kind {
        ManaKind::White => 0,
        ManaKind::Blue => 1,
        ManaKind::Black => 2,
        ManaKind::Red => 3,
        ManaKind::Green => 4,
        ManaKind::Colorless => 5,
    }
}

#[derive(Clone)]
pub struct HypotheticalPosition {
    pub(super) engine: Box<MagicEngine>,
    pub(super) id: u64,
    /// The canonical state hash, computed once if the planning keys ask.
    state_hash: OnceLock<Hash256>,
    /// The rules key of the state, computed once per position.
    /// The rules key, and the label each root binding's object has in it.
    rules_key: OnceLock<(Hash256, Vec<Option<u32>>)>,
    /// Fast single-search transposition key, computed once per position.
    fast_rules_key: OnceLock<Hash256>,
    /// The rules key without the random number generator, for proofs.
    proof_rules_key: OnceLock<Hash256>,
    /// Who decides here, computed once per position.
    actor: OnceLock<PlayerId>,
    pub(super) planning_certified: bool,
    /// Whether internal search nodes may emit direct `ObjectId`-encoded
    /// handles and bypass `ViewerProjection` / `MagicView`. Never enabled on
    /// roots, `SearchMemo`-shared trees, or external API positions.
    pub(super) direct_handles: bool,
    /// Whether target choices leave out the targets an ability plainly
    /// wastes itself on; see [`Self::with_target_pruning`].
    pub(super) prune_targets: bool,
    /// A player whose hand the search treats as holding nothing to cast; see
    /// [`Self::with_inert_hand`].
    pub(super) inert_hand: Option<PlayerId>,
    next_command: u64,
    // Immutable actor projection; shared by forks until the next engine mutation.
    pub(super) action_context: OnceLock<Arc<super::simulation_actions::Context>>,
    // Lightweight handle table for direct step-action enumeration; cleared with action_context.
    pub(super) step_handles: OnceLock<Arc<super::direct_step_actions::DirectHandleTable>>,
    /// Shared by every fork: set at the root and never written after.
    pub(super) root_bindings: Arc<BTreeMap<AnalysisHandle, ObjectId>>,
    pub(super) profile: super::SimulationProfileId,
    pub(super) declared_decks: Arc<Vec<super::SimulationDecklist>>,
    pub(super) prior_commitment: Option<Hash256>,
    pub(super) semantic_pending: Option<Hash256>,
}

#[allow(
    clippy::large_enum_variant,
    reason = "a completed transition is the common case and its position is used in place; boxing it would add an allocation to every search node"
)]
pub enum SimulationTransition {
    Complete {
        position: HypotheticalPosition,
        work_used: u32,
        horizon_cost: super::SimulationHorizonCost,
    },
    WorkLimit {
        work_used: u32,
    },
    /// Production refused the action the enumeration proposed.
    ///
    /// The two can disagree: an X spell may offer a value of X whose
    /// targeting then has nothing legal to choose, which only the
    /// announcement discovers. One missing edge is not a position the search
    /// cannot read, so this is a transition and not an error.
    Illegal {
        work_used: u32,
    },
}

impl HypotheticalPosition {
    pub(super) fn new(
        mut engine: MagicEngine,
        id: u64,
        root_bindings: BTreeMap<AnalysisHandle, ObjectId>,
    ) -> Self {
        // An independently owned engine: nothing else mutates it between
        // commands, so commit and fence hashes are search's to keep.
        engine.execution_mode = crate::ExecutionMode::Search;
        // A search drops the event history after every command, so its root
        // drops it too: the root is then the same position as its state
        // reached inside the search, which a key, a memo that outlives the
        // search and a loop back to the root all read. What the rules read
        // of the turn so far is kept in the state instead (`turn_history`).
        engine.batches.clear();
        Self {
            engine: Box::new(engine),
            state_hash: OnceLock::new(),
            rules_key: OnceLock::new(),
            fast_rules_key: OnceLock::new(),
            proof_rules_key: OnceLock::new(),
            actor: OnceLock::new(),
            planning_certified: false,
            direct_handles: false,
            prune_targets: false,
            inert_hand: None,
            id,
            next_command: 1,
            action_context: OnceLock::new(),
            step_handles: OnceLock::new(),
            root_bindings: Arc::new(root_bindings),
            profile: super::SimulationProfileId::PrintedCombatV1,
            declared_decks: Arc::new(Vec::new()),
            prior_commitment: None,
            semantic_pending: None,
        }
    }

    /// Enables `ObjectId`-native direct handle encoding for internal search
    /// tree nodes (never used on root positions or shared-memo searches).
    #[must_use]
    pub(crate) const fn with_direct_handles(mut self) -> Self {
        self.direct_handles = true;
        self
    }

    /// Whether this position uses `ObjectId`-native direct handles.
    #[must_use]
    pub(crate) const fn uses_direct_handles(&self) -> bool {
        self.direct_handles
    }

    /// Fast O(1) proof that a vanilla-combat `DeclareAttackers` or
    /// `DeclareBlockers` window has at least two legal declarations, avoiding
    /// `Context::new` and `preview_block_groups` inside `advance_forced`.
    #[must_use]
    pub(crate) fn vanilla_combat_choice_not_forced(&self) -> bool {
        super::direct_search::vanilla_combat_choice_not_forced(&self.engine)
    }

    /// Whether this position sits at a settled `DeclareAttackers` or
    /// `DeclareBlockers` declaration window whose enumerated decisions form a
    /// strict prefix independent of the requested bound.
    #[must_use]
    pub(crate) fn is_combat_declaration_window(&self) -> bool {
        use crate::state::{CombatStage, PriorityState, StepKind};
        if self.engine.in_flight.is_some()
            || !matches!(
                self.engine.active_flow().priority,
                PriorityState::Unavailable
            )
        {
            return false;
        }
        let Some(combat) = self.engine.active_flow().combat.as_ref() else {
            return false;
        };
        matches!(
            (self.engine.active_flow().turn.step, combat.stage),
            (Some(StepKind::DeclareAttackers), CombatStage::Beginning)
                | (
                    Some(StepKind::DeclareBlockers),
                    CombatStage::AttackersDeclared
                )
        )
    }

    /// This position, and every position reached from it, offering no
    /// target an ability plainly wastes itself on: a harmful ability's own
    /// targets, a helpful one's opposing targets, unless the board makes
    /// the direction unplain. For a search; the complete choices are what
    /// every other reader of the legal actions expects.
    #[must_use]
    pub fn with_target_pruning(mut self) -> Self {
        self.prune_targets = true;
        self.action_context.take();
        self.step_handles.take();
        self
    }

    /// The name of the card `handle` names here, for a diagnostic.
    #[doc(hidden)]
    #[must_use]
    pub fn card_name(&self, handle: AnalysisHandle) -> Option<String> {
        let context = super::simulation_actions::Context::new(self, self.actor()).ok()?;
        let definition = self.engine.card_definition(context.object(handle).ok()?)?;
        self.engine
            .pack
            .name_for_definition(definition)
            .map(str::to_owned)
    }

    /// This position, and every position reached from it, with `player`
    /// casting nothing from hand: a null world, the deal as sampled but the
    /// opponent's cards, drawn or dealt, no use to them. Lands are still
    /// played. A search policy, never a rule; the position's key says so, so
    /// that no memo hands its actions to the world it was dealt from.
    #[must_use]
    pub fn with_inert_hand(mut self, player: PlayerId) -> Self {
        self.inert_hand = Some(player);
        self.action_context.take();
        self.step_handles.take();
        self.rules_key.take();
        self.fast_rules_key.take();
        self
    }

    /// A search position over an engine of its own, with no reference
    /// graph: for benches and tests of the search itself.
    #[doc(hidden)]
    #[must_use]
    pub fn from_engine(engine: MagicEngine) -> Self {
        Self::new(engine, 0, BTreeMap::new())
    }

    pub(super) fn simulation_export(
        &self,
        viewer: PlayerId,
    ) -> Result<crate::game::projection::simulation::SimulationExport, SimulationError> {
        if self.declared_decks.is_empty() {
            self.engine.simulation_export(viewer)
        } else {
            self.engine
                .simulation_export_with_profile(viewer, &self.declared_decks, self.profile)
        }
    }

    #[must_use]
    pub const fn hypothesis_id(&self) -> u64 {
        self.id
    }

    #[must_use]
    pub fn fork(&self) -> Self {
        let _span = crate::state::profile::span("fork");
        self.clone()
    }

    #[must_use]
    pub fn observe(&self, viewer: PlayerId) -> MagicView {
        self.engine.project(viewer)
    }

    /// The engine itself, for a bench that times one engine query.
    #[doc(hidden)]
    #[must_use]
    pub fn engine(&self) -> &MagicEngine {
        &self.engine
    }

    #[must_use]
    pub fn terminal(&self) -> Option<VisibleTerminal> {
        self.engine.project_terminal()
    }

    /// How far `actor` has come, read straight from the state: a terminal
    /// win or loss first, then the other players' life, the mana floating,
    /// the creatures on each side and what is left in hand. It orders the
    /// edges out of a position and is never a value: a search takes every
    /// edge, this only says which first.
    #[must_use]
    pub fn progress(&self, actor: PlayerId) -> i64 {
        use crate::state::{ObjectRole, ZoneKind};
        if let Some(terminal) = self.terminal() {
            return if terminal.winners.contains(&actor) {
                i64::MAX / 2
            } else {
                i64::MIN / 2
            };
        }
        let query = self.engine.rules_query();
        let mut score = 0_i64;
        let mut least_life = i64::MAX;
        for player in &query.active_game().player_ring {
            let Some(state) = query.player(*player) else {
                continue;
            };
            if *player == actor {
                let floating = state
                    .mana
                    .iter()
                    .map(|unit| unit.amount.get().clamp(0, 1_000))
                    .sum::<i64>();
                let hand = query
                    .objects_in(query.location(ZoneKind::Hand, Some(*player)))
                    .len();
                score += floating * 70 - i64::try_from(hand).unwrap_or(0) * 20;
            } else {
                let life = state.life.get().clamp(-1_000_000, 1_000_000);
                least_life = least_life.min(life);
                score -= life * 50;
            }
        }
        let creature = self.engine.pack.creature_type();
        let land = self.engine.pack.land_type();
        let mut own_power = 0_i64;
        let mut characteristics = self.engine.characteristic_query();
        for object in query.objects_in(query.location(ZoneKind::Battlefield, None)) {
            let Some(state) = query.object(*object) else {
                continue;
            };
            let ObjectRole::Permanent(permanent) = &state.role else {
                continue;
            };
            let Ok(current) = characteristics.derive(*object) else {
                continue;
            };
            // An untapped land is an option kept: mana that could still be
            // spent this turn.
            if land.is_some_and(|land| current.type_line.card_types.contains(&land)) {
                if current.controller == Some(actor) && !permanent.tapped {
                    score += 10;
                }
                continue;
            }
            if !creature.is_some_and(|creature| current.type_line.card_types.contains(&creature)) {
                // Any other permanent deployed is progress for its controller.
                if current.controller == Some(actor) {
                    score += 40;
                }
                continue;
            }
            let power = current
                .power
                .map_or(0, vizier_core::CheckedI64::get)
                .clamp(0, 1_000_000);
            // What a creature can do counts with what it is: an ability
            // granted to it is progress for its controller.
            let abilities =
                i64::try_from(current.abilities.len() + current.keywords.len()).unwrap_or(0);
            match current.controller {
                Some(controller) if controller == actor => {
                    own_power += power;
                    score += 10 + power * 10 + abilities * 8;
                }
                Some(_) if permanent.tapped => score -= 5 + power * 2 + abilities * 2,
                Some(_) => score -= 50 + power * 10 + abilities * 8,
                None => {}
            }
        }
        let _ = (own_power, least_life);
        score
    }

    /// The mana kinds this position assumes `player` can produce without
    /// bound, as a search that found a loop producing them assumed.
    #[must_use]
    pub fn assumed_unbounded_mana(&self, player: PlayerId) -> Vec<ManaKind> {
        self.engine
            .assumed_unbounded_mana
            .get(&player)
            .map_or_else(Vec::new, |assumption| assumption.kinds.kinds())
    }

    /// This position under the further assumption that `player` can produce
    /// any amount of `kinds`, the loop `loop_steps` names having made them;
    /// `None` when it already assumed them. A payment then takes those kinds
    /// as given, a variable they pay ranges over what the board could use,
    /// the loop's own announcements are not offered again, since the
    /// assumption is what they were for, and the key tells the assumed
    /// position apart.
    #[must_use]
    pub fn assume_unbounded_mana(
        &self,
        player: PlayerId,
        kinds: &[ManaKind],
        loop_steps: &[(u64, u32)],
    ) -> Option<Self> {
        let current = self
            .engine
            .assumed_unbounded_mana
            .get(&player)
            .cloned()
            .unwrap_or_default();
        let kinds = current.kinds.union(ManaKindSet::from_kinds(kinds));
        if kinds == current.kinds {
            return None;
        }
        let mut steps = current.loop_steps;
        for step in loop_steps {
            if !steps.contains(step) {
                steps.push(*step);
            }
        }
        steps.sort_unstable();
        let mut position = self.clone();
        position.engine.assumed_unbounded_mana.insert(
            player,
            ManaLoopAssumption {
                kinds,
                loop_steps: steps,
            },
        );
        // Everything remembered about what the player can pay is stale.
        position.engine.state.memo_epoch.renew();
        position.action_context = OnceLock::new();
        position.step_handles = OnceLock::new();
        Some(position)
    }

    /// The loop step a decision is, when it announces a mana ability or an
    /// activated ability: the source's identity with the ability's ordinal,
    /// a mana ability marked in the high bit.
    #[must_use]
    pub fn loop_step_of(&self, decision: &SimulationDecision) -> Option<(u64, u32)> {
        use super::SimulationActionKind;
        let (source, ordinal, mana) = match decision.steps.first()?.kind {
            SimulationActionKind::ActivateMana {
                source, ordinal, ..
            } => (source, ordinal, true),
            SimulationActionKind::ActivateAbility { source, ordinal } => (source, ordinal, false),
            _ => return None,
        };
        let object = if let Some(direct) = super::direct_search::decode_direct_handle(source) {
            direct
        } else {
            let context = super::simulation_actions::Context::new(self, self.actor()).ok()?;
            context.object(source).ok()?
        };
        let identity = (u64::from(object.generation) << 32) | u64::from(object.slot);
        Some((identity, if mana { ordinal | (1 << 31) } else { ordinal }))
    }

    /// The loop steps the assumption for `player` stands in for.
    #[must_use]
    pub fn assumed_loop_steps(&self, player: PlayerId) -> &[(u64, u32)] {
        self.engine
            .assumed_unbounded_mana
            .get(&player)
            .map_or(&[], |assumption| assumption.loop_steps.as_slice())
    }

    /// A witness of `player`'s mana loops: the rules key of the state with
    /// the player's mana pool left out, and that pool by kind. Two positions
    /// on one line with equal keys and a pool that only grew show a loop the
    /// player can repeat for any amount of the kinds that grew.
    #[must_use]
    pub fn mana_loop_witness(&self, player: PlayerId) -> Option<(Hash256, [u32; 6])> {
        let game = self.engine.state.active_game_id();
        let pool = {
            let state = self.engine.rules_query().player(player)?;
            let mut pool = [0_u32; 6];
            for unit in &state.mana {
                let amount = u32::try_from(unit.amount.get()).unwrap_or(0);
                pool[mana_kind_index(unit.kind)] =
                    pool[mana_kind_index(unit.kind)].saturating_add(amount);
            }
            pool
        };
        let mut without_pool = self.engine.state.clone();
        without_pool
            .instances
            .get_mut(game)
            .and_then(|instance| instance.players.get_mut(&player))?
            .mana
            .clear();
        Some((without_pool.rules_key(), pool))
    }

    /// How many objects are on the stack.
    #[must_use]
    pub fn stack_size(&self) -> usize {
        use crate::state::ZoneKind;
        let query = self.engine.rules_query();
        query
            .objects_in(query.location(ZoneKind::Stack, None))
            .len()
    }

    #[must_use]
    pub fn actor(&self) -> PlayerId {
        *self.actor.get_or_init(|| decision_actor(&self.engine))
    }

    /// The ordinal of the turn in progress.
    #[must_use]
    pub fn turn_ordinal(&self) -> u64 {
        self.engine.active_flow().turn.ordinal
    }

    /// The rules-owned step timestamp, independent of commands and priority
    /// handoffs within that step. Opening-hand decisions precede turn
    /// progression and retain their own decision horizon.
    #[must_use]
    pub fn step_ordinal(&self) -> Option<u64> {
        (!crate::game::turn::in_opening_setup(&self.engine.state))
            .then_some(self.engine.active_flow().turn.step_ordinal)
    }

    /// Whether `after` is this position with the move given to another
    /// player and nothing else changed: the same step and stack, nothing
    /// in flight. A pass that reaches it has only handed priority over.
    #[must_use]
    pub fn handed_priority_over(&self, after: &Self) -> bool {
        super::simulation_planning::PriorityWindow::of(self).handed_over(after)
    }

    /// Whether `after` is this position with the move kept and nothing
    /// else changed: the same player to act in the same step, the same
    /// stack, nothing in flight. A mana ability activated on its own
    /// reaches it.
    #[must_use]
    pub fn kept_priority_in(&self, after: &Self) -> bool {
        super::simulation_planning::PriorityWindow::of(self).kept(after)
    }

    /// The canonical hash of the engine state, for the planning keys of the
    /// prototype policy; the search's own key is [`Self::rules_key`].
    #[must_use]
    pub(super) fn state_hash(&self) -> Hash256 {
        *self
            .state_hash
            .get_or_init(|| self.engine.state.canonical_hash())
    }

    /// The rules key of the engine state: everything the rules can read, with
    /// identities as labels, so that positions reached by different routes
    /// to the same board share it.
    #[must_use]
    pub fn rules_key(&self) -> Hash256 {
        self.labelled().0
    }

    /// The rules key and each root binding's label in it, computed together:
    /// a binding names its object by the label it has in the key, so two roots
    /// built from one view name one position alike whatever identities each
    /// gave its objects.
    fn labelled(&self) -> &(Hash256, Vec<Option<u32>>) {
        self.rules_key.get_or_init(|| {
            let masked;
            let state = if self.engine.assumed_unbounded_mana.is_empty() {
                &self.engine.state
            } else {
                // Mana of an assumed kind is there in any amount: the pool's
                // units of it tell no two positions apart, so a loop that
                // only makes more of it comes back to the same key.
                masked = self.masked_state();
                &masked
            };
            if self.root_bindings.is_empty() {
                return (state.rules_key(), Vec::new());
            }
            let bound = self.root_bindings.values().copied().collect::<Vec<_>>();
            state.rules_key_labelling(&bound)
        })
    }

    #[doc(hidden)]
    #[must_use]
    pub fn rules_key_trace(&self) -> Vec<String> {
        self.engine.state.rules_key_trace()
    }

    /// A key for this fully specified hypothesis; never a live private hash.
    /// Two positions with equal keys are the same for every rule and every
    /// legal continuation, whatever route reached them.
    #[must_use]
    pub fn transposition_key(&self) -> Hash256 {
        let _span = crate::state::profile::span("transposition_key");
        crate::state::search_profile::count("key");
        self.position_key(true)
    }

    /// Fast single-search transposition key using non-cryptographic hashing
    /// on settled single-game states, falling back to [`Self::transposition_key`]
    /// when any complex feature is present.
    #[must_use]
    pub fn fast_transposition_key(&self) -> Hash256 {
        let _span = crate::state::profile::span("transposition_key");
        crate::state::search_profile::count("key");
        *self.fast_rules_key.get_or_init(|| {
            if self.engine.in_flight.is_none()
                && self.engine.assumed_unbounded_mana.is_empty()
                && self.semantic_pending.is_none()
                && self.prior_commitment.is_none()
                && self.engine.rules_query().has_static_free_battlefield()
            {
                let bound: Vec<(u64, ObjectId)> = self
                    .root_bindings
                    .iter()
                    .map(|(handle, obj)| (handle.0, *obj))
                    .collect();
                if let Some(state_key) = self.engine.state.try_fast_search_key(&bound, true) {
                    return mix_fast_position_key(
                        self.id,
                        self.planning_certified,
                        self.inert_hand,
                        state_key,
                    );
                }
            }
            self.position_key(true)
        })
    }

    /// Whether this position's key is the same whatever route reached it.
    /// A suspended command's cursor is hashed into the key and records the
    /// command that opened it -- its identifier, the revision, the event and
    /// transaction it began at -- so one position reached by two routes can
    /// carry two keys while a command is in flight. Two such keys are only
    /// a transposition the table misses; a fact filed under the parent's key
    /// for the child's, though, would be read back wrong.
    #[must_use]
    pub fn key_is_route_free(&self) -> bool {
        self.engine.in_flight.is_none()
    }

    /// A key of what the rules can read and the hypothesis's own terms,
    /// without the hypothesis's identity or the handles its decisions use:
    /// what a position is worth to a proof depends on neither, so a proof
    /// table keyed by it serves one decision after another, whatever
    /// handles each names its objects by.
    #[must_use]
    pub fn proof_key(&self) -> Hash256 {
        self.position_key(false)
    }

    /// What the proof key is made of, for a trace.
    #[doc(hidden)]
    #[must_use]
    pub fn proof_key_parts(&self) -> String {
        format!(
            "certified={} pending={} prior={} in_flight={} assumed={} rules={:02x?}",
            self.planning_certified,
            self.semantic_pending.is_some(),
            self.prior_commitment.is_some(),
            self.engine.in_flight.is_some(),
            self.engine.assumed_unbounded_mana.len(),
            &self.rules_key().0[..4]
        )
    }

    /// The rules key without the random number generator, computed once.
    fn rules_key_for_proof(&self) -> Hash256 {
        *self.proof_rules_key.get_or_init(|| {
            if self.engine.assumed_unbounded_mana.is_empty() {
                return self.engine.state.rules_key_without_rng();
            }
            self.masked_state().rules_key_without_rng()
        })
    }

    /// The state with the mana of every assumed kind left out of its pool.
    fn masked_state(&self) -> MagicState {
        let game = self.engine.state.active_game_id();
        let mut state = self.engine.state.clone();
        for (player, assumption) in &self.engine.assumed_unbounded_mana {
            if let Some(state) = state
                .instances
                .get_mut(game)
                .and_then(|instance| instance.players.get_mut(player))
            {
                state
                    .mana
                    .retain(|unit| !assumption.kinds.contains(unit.kind));
            }
        }
        state
    }

    fn position_key(&self, with_identity: bool) -> Hash256 {
        let mut hash = CanonicalHasher::new(b"vizier-hypothesis-position-v2");
        if with_identity {
            hash.u64(self.id);
        }
        hash.bool(self.planning_certified);
        if let Some(player) = self.inert_hand {
            hash.bytes(b"inert hand");
            hash.u32(player.0);
        }
        for (player, assumption) in &self.engine.assumed_unbounded_mana {
            hash.u32(player.0);
            hash.tag(assumption.kinds.bits());
            hash.u64(assumption.loop_steps.len() as u64);
            for (identity, ordinal) in &assumption.loop_steps {
                hash.u64(*identity);
                hash.u32(*ordinal);
            }
        }
        hash.bool(self.semantic_pending.is_some());
        if let Some(pending) = self.semantic_pending {
            hash.hash(pending);
        }
        hash.bool(self.prior_commitment.is_some());
        if let Some(prior) = self.prior_commitment {
            hash.hash(prior);
        }
        if with_identity {
            // Each root handle by the label its object has in the rules key,
            // or as naming nothing. Two routes to one board share the rules
            // key even where a root-bound object was made anew on one of
            // them; the handle then names a live object in one position and
            // nothing in the other, the handles after it are numbered
            // differently, and a decision read back from the other would name
            // other objects. Labels rather than identities let two roots built
            // from one view share positions, and a seat's searches a memo.
            hash.u64(self.root_bindings.len() as u64);
            for (handle, label) in self.root_bindings.keys().zip(&self.labelled().1) {
                hash.u64(handle.0);
                hash.bool(label.is_some());
                if let Some(label) = label {
                    hash.u32(*label);
                }
            }
        }
        hash.hash(if with_identity {
            self.rules_key()
        } else {
            self.rules_key_for_proof()
        });
        // Suspended command state also affects the legal continuation.
        hash.bool(self.engine.in_flight.is_some());
        if let Some(in_flight) = &self.engine.in_flight {
            hash.hash(in_flight.resolved_resume_hash());
        }
        hash.finish()
    }

    /// Typed, viewer-scoped semantic information key.
    #[must_use]
    pub fn information_key(&self, viewer: PlayerId) -> Hash256 {
        super::simulation_actions::information_key(self, viewer)
    }

    /// # Errors
    /// Unsupported mandatory choices fail explicitly. Bounded prefixes carry
    /// `complete=false`, as do currently omitted optional payment choices.
    pub fn legal_actions(&self, limit: usize) -> Result<SimulationActions, SimulationError> {
        super::simulation_actions::legal_actions(self, limit)
    }

    /// This position with `part` of a payment staged on the payment in
    /// flight: a step of the search's walk over the ways to pay, never a
    /// command. `None` when the payment cannot take it.
    ///
    /// # Errors
    /// An action that is not a part of a payment, or a handle that binds to
    /// no object.
    pub(super) fn staged(&self, part: &SimulationAction) -> Result<Option<Self>, SimulationError> {
        let part = self.payment_part(part)?;
        let mut position = self.unprojected();
        Ok(position
            .engine
            .stage_payment(part)
            .is_ok()
            .then_some(position))
    }

    /// The part of a payment `part` names here, bound to its object: a
    /// handle names an object in this position only.
    ///
    /// # Errors
    /// An action that is not a part of a payment, or a handle that binds to
    /// no object.
    pub(super) fn payment_part(
        &self,
        part: &SimulationAction,
    ) -> Result<crate::game::PaymentPart, SimulationError> {
        if self.semantic_pending.is_none()
            && let Some(direct) = super::direct_step_actions::try_direct_payment_part(self, part)
        {
            return Ok(direct);
        }
        let context = super::simulation_actions::Context::new(self, part.player)?;
        Ok(match part.kind {
            SimulationActionKind::PaySource {
                source,
                ordinal,
                mana,
                counters_removed,
                sacrifice,
                ref accepted,
            } => {
                let activation = crate::ManaAbilityActivation {
                    source: context.object(source)?,
                    ability_ordinal: ordinal,
                    mana_kind: mana,
                    counters_removed,
                    sacrifice: sacrifice.map(|handle| context.object(handle)).transpose()?,
                };
                match accepted {
                    None => crate::game::PaymentPart::Source(activation),
                    Some(accepted) => crate::game::PaymentPart::SourceWithRewards(
                        activation,
                        super::simulation_triggered_mana::bind(accepted, |source| {
                            context.object(source)
                        })?,
                    ),
                }
            }
            SimulationActionKind::SpendFloating(unit) => crate::game::PaymentPart::Floating(unit),
            SimulationActionKind::PaySpecial(handle) => {
                crate::game::PaymentPart::Special(context.effect(handle)?)
            }
            SimulationActionKind::SacrificeForPayment(handle) => {
                crate::game::PaymentPart::Sacrifice(context.object(handle)?)
            }
            SimulationActionKind::RemoveCounterForPayment(offer) => {
                crate::game::PaymentPart::Counter(crate::state::CounterPick {
                    object: context.object(offer.object)?,
                    kind: offer.kind,
                })
            }
            _ => return Err(SimulationError::InvalidAction),
        })
    }

    /// The whole payment `parts` make, by this position's handles: the
    /// payment a walk that staged them pays from here.
    ///
    /// # Errors
    /// A part whose object has no handle here.
    pub(super) fn payment_action(
        &self,
        player: PlayerId,
        parts: &[crate::game::PaymentPart],
    ) -> Result<SimulationAction, SimulationError> {
        let context = super::simulation_actions::Context::new(self, player)?;
        let mut selection = super::SimulationPaymentSelection::default();
        let mut rewards = crate::PaymentTriggeredMana::new();
        for part in parts {
            match part {
                crate::game::PaymentPart::Source(activation)
                | crate::game::PaymentPart::SourceWithRewards(activation, _) => {
                    selection.sources.push(super::SimulationManaActivation {
                        source: context.bound_object(activation.source)?,
                        ordinal: activation.ability_ordinal,
                        mana: activation.mana_kind,
                        sacrifice: activation
                            .sacrifice
                            .map(|object| context.bound_object(object))
                            .transpose()?,
                        counters_removed: activation.counters_removed,
                    });
                    if let crate::game::PaymentPart::SourceWithRewards(_, accepted) = part {
                        rewards.insert(activation.source, accepted.clone());
                    }
                }
                crate::game::PaymentPart::Floating(unit) => selection.floating.push(*unit),
                crate::game::PaymentPart::Sacrifice(object) => {
                    selection.sacrifices.push(context.bound_object(*object)?);
                }
                crate::game::PaymentPart::Counter(pick) => {
                    selection.counters.push(super::SemanticCounterOffer {
                        object: context.bound_object(pick.object)?,
                        kind: pick.kind,
                    });
                }
                crate::game::PaymentPart::Special(effect) => {
                    selection
                        .special_sources
                        .push(context.bound_effect(*effect)?);
                }
            }
        }
        selection.triggered_mana =
            super::simulation_triggered_mana::project_payment(&rewards, |source| {
                context.bound_object(source)
            })?;
        Ok(SimulationAction {
            player,
            kind: SimulationActionKind::Pay(selection),
        })
    }

    /// This position with the floating mana auto-pay would spend staged on
    /// the payment in flight, and the units it stages.
    pub(super) fn staged_auto_floating(&self) -> (Self, Vec<u32>) {
        let mut position = self.unprojected();
        position.engine.choose_floating_for_auto_pay();
        let units = position
            .engine
            .in_flight
            .as_ref()
            .map(|cursor| cursor.spent_floating.clone())
            .unwrap_or_default();
        (position, units)
    }

    /// A fork with nothing projected from its engine, which is about to
    /// change outside a production transition.
    fn unprojected(&self) -> Self {
        let mut position = self.fork();
        position.action_context.take();
        position.step_handles.take();
        position.rules_key.take();
        position.fast_rules_key.take();
        position.proof_rules_key.take();
        position.state_hash.take();
        position.actor.take();
        position
    }

    /// Executes one production transition on a private fork. The work budget
    /// bounds the boundary iterations of that transition; a transition that
    /// exceeds it is a work limit, never an evaluable child. Rules work is
    /// charged as one unit per completed transition.
    ///
    /// # Errors
    /// Rejects invalid sources, stale choices, or a production rules fault.
    pub fn fork_after(
        &self,
        action: &SimulationAction,
        work_budget: u32,
    ) -> Result<SimulationTransition, SimulationError> {
        if is_payment_part(action) {
            return self.stage_part(action, work_budget);
        }
        let Some(command) = self.prepare_action(action, work_budget)? else {
            return Ok(SimulationTransition::WorkLimit { work_used: 0 });
        };
        self.fork()
            .advance_command(action.player, command, work_budget)
    }

    /// A part of a payment as a transition: staged, never a command, and
    /// charged one unit of work as the step it stands for. A hypothetical
    /// payment is walked one part at a time; a player pays whole.
    fn stage_part(
        &self,
        action: &SimulationAction,
        work_budget: u32,
    ) -> Result<SimulationTransition, SimulationError> {
        if work_budget == 0 {
            return Ok(SimulationTransition::WorkLimit { work_used: 0 });
        }
        if action.player != self.actor() {
            return Err(SimulationError::InvalidAction);
        }
        let origin = super::simulation_planning::PlanningOrigin::capture(self, false);
        let Some(position) = self.staged(action)? else {
            return Ok(SimulationTransition::Illegal { work_used: 1 });
        };
        if !position.engine.in_flight.as_ref().is_some_and(|cursor| {
            matches!(
                cursor.stage,
                crate::game::in_flight::InFlightStage::Payment(_)
            )
        }) {
            return Err(SimulationError::Rules);
        }
        let horizon_cost = origin.horizon_cost_for_staged_payment(&position);
        Ok(SimulationTransition::Complete {
            position,
            work_used: 1,
            horizon_cost,
        })
    }

    /// Advances an already-owned hypothetical position without another fork.
    /// The same production command and work accounting own both entry points.
    ///
    /// # Errors
    /// Rejects invalid actions or rules faults, consuming this private position.
    pub fn advance_owned(
        self,
        action: &SimulationAction,
        work_budget: u32,
    ) -> Result<SimulationTransition, SimulationError> {
        if is_payment_part(action) {
            return self.stage_part(action, work_budget);
        }
        let Some(command) = self.prepare_action(action, work_budget)? else {
            return Ok(SimulationTransition::WorkLimit { work_used: 0 });
        };
        self.advance_command(action.player, command, work_budget)
    }

    /// Whether passing is the actor's one legal action, found without a
    /// view; see [`crate::MagicEngine::only_pass_offered`].
    #[must_use]
    pub fn only_pass(&self) -> bool {
        self.pass_offers() == Some(true)
    }

    /// What the actor may do with priority, found without a view; `None`
    /// where the offers do not say. See [`crate::MagicEngine::priority_offers`].
    #[must_use]
    pub fn pass_offers(&self) -> Option<bool> {
        if self.semantic_pending.is_some()
            || self.prior_commitment.is_some()
            // Native offers include casts that this search policy removes.
            // Let the caller enumerate the filtered actions for this actor.
            || self.inert_hand == Some(self.actor())
        {
            return None;
        }
        self.engine.priority_offers(self.actor())
    }

    /// Whether this position already has a cached actor action context.
    pub(crate) fn has_cached_context(&self) -> bool {
        self.action_context.get().is_some()
    }

    /// Whether the actor holds priority and nothing else is asked of anyone:
    /// a window whose one continuation that announces nothing is to pass.
    /// Read from the flow, without a view.
    #[must_use]
    pub fn priority_window_open(&self) -> bool {
        self.semantic_pending.is_none()
            && self.prior_commitment.is_none()
            && self.engine.in_flight.is_none()
            && self.terminal().is_none()
            && self.engine.priority_holder() == Some(self.actor())
    }

    /// Passes priority for the actor, as advancing by a pass does, without
    /// a view to name the command.
    ///
    /// # Errors
    /// As [`Self::advance_owned`].
    pub fn advance_pass(self, work_budget: u32) -> Result<SimulationTransition, SimulationError> {
        if work_budget == 0 {
            return Ok(SimulationTransition::WorkLimit { work_used: 0 });
        }
        let player = self.actor();
        self.advance_command(player, crate::MagicCommand::PassPriority, work_budget)
    }

    fn prepare_action(
        &self,
        action: &SimulationAction,
        work_budget: u32,
    ) -> Result<Option<crate::MagicCommand>, SimulationError> {
        if work_budget == 0 {
            return Ok(None);
        }
        if action.player != self.actor() {
            return Err(SimulationError::InvalidAction);
        }
        if self.semantic_pending.is_none() {
            if let Some(cmd) = super::direct_search::try_direct_command(&self.engine, action) {
                return Ok(Some(cmd));
            }
            if let Some(cmd) = super::direct_step_actions::try_direct_step_command(self, action) {
                return Ok(Some(cmd));
            }
        }
        super::simulation_actions::command(self, action).map(Some)
    }

    pub(super) fn advance_command(
        self,
        player: PlayerId,
        command: crate::MagicCommand,
        work_budget: u32,
    ) -> Result<SimulationTransition, SimulationError> {
        let _span = crate::state::profile::span("advance_command");
        crate::state::search_profile::count("transition");
        let origin = super::simulation_planning::PlanningOrigin::capture(
            &self,
            matches!(command, crate::MagicCommand::PassPriority),
        );
        let mut position = self;
        // No projection or issued handle may cross a production transition.
        position.action_context.take();
        position.step_handles.take();
        position.rules_key.take();
        position.fast_rules_key.take();
        position.proof_rules_key.take();
        position.state_hash.take();
        position.actor.take();
        // One slice of the whole budget: the engine yields only past it,
        // and no intermediate working state is cloned.
        position
            .engine
            .set_work_budget(work_budget)
            .map_err(|_| SimulationError::WorkBudget)?;
        position.next_command = position
            .next_command
            .checked_add(1)
            .ok_or(SimulationError::Rules)?;
        let semantic_pending = position.semantic_pending.take();
        let engine = &mut position.engine;
        let before_revision = engine.state.revision;
        let mut meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(position.next_command),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        };
        if let Some(in_flight) = &engine.in_flight {
            // A decision resumes its original transaction identity/fence, even
            // when a different player is the choice authority.
            if engine.decision_authority(in_flight.decision_player) != Some(player) {
                return Err(SimulationError::InvalidAction);
            }
            // The action names the authenticated authority; production needs
            // the rules subject. Keep the actor separate from that subject.
            meta.player = in_flight.decision_player;
            meta.command_id = in_flight.meta.command_id;
            meta.base_revision = in_flight.meta.base_revision;
        }
        // A tally needs every answer. A root does not hold another player's
        // secret one.
        if !matches!(command, crate::MagicCommand::PassPriority)
            && crate::game::resolution_evaluation::voting::hidden_tally_due(engine)
        {
            return Err(SimulationError::IncompleteKnowledge);
        }
        let span_submit = crate::state::profile::span("advance_submit");
        // Armed only by a diagnostic run: a fault names itself but not the
        // position it came from, and the position is what a fix needs.
        let captured = super::fault_capture::armed()
            .then(|| (Box::new(engine.state.clone()), format!("{command:?}")));

        let outcome = if let Some(expected) = semantic_pending {
            if engine
                .in_flight
                .as_ref()
                .is_none_or(|cursor| cursor.resolved_resume_hash() != expected)
            {
                return Err(SimulationError::InvalidAction);
            }
            crate::game::mulligan_choice::execute_semantic_choice(engine, meta, &command)
        } else {
            engine.submit_search_command(meta, command)
        };
        drop(span_submit);
        let _span_after = crate::state::profile::span("advance_after");
        let work_used = 1;
        match outcome {
            MagicOutcome::WorkYield(_) => Ok(SimulationTransition::WorkLimit { work_used }),
            // An enumeration proposes and production decides. An X spell
            // can offer a value of X whose targeting then has nothing legal
            // to choose, which only the announcement discovers, and that is
            // one edge missing rather than a position nobody can read. This
            // used to abort the entire search from the root.
            MagicOutcome::Rejected(_) => Ok(SimulationTransition::Illegal { work_used }),
            MagicOutcome::Faulted(fault) => {
                if let Some((state, command)) = captured {
                    super::fault_capture::record(fault, state, command, player);
                }
                Err(SimulationError::RulesFault(fault))
            }
            _ => {
                // Only committed batches change the state; a suspended or
                // cancelled outcome changes the in-flight cursor alone.
                let state_changed = engine.state.revision != before_revision;
                // Search does not need to retain every ancestor's event journal
                // or command deduplication map. State/in-flight semantics remain.
                if semantic_pending.is_some() {
                    position.semantic_pending = engine
                        .in_flight
                        .as_ref()
                        .map(crate::game::in_flight::InFlightAction::resolved_resume_hash);
                }
                engine.discard_search_history();
                let horizon_cost = origin.horizon_cost(&position, &outcome, state_changed);
                Ok(SimulationTransition::Complete {
                    position,
                    work_used,
                    horizon_cost,
                })
            }
        }
    }

    pub(super) fn advance_fused_simple_decision(
        &self,
        player: PlayerId,
        work_budget: u32,
        steps: u32,
        run: impl FnOnce(&mut MagicEngine, MagicCommandMeta) -> Option<MagicOutcome>,
    ) -> Result<FusedDecision, SimulationError> {
        if work_budget < steps
            || self.engine.execution_mode != crate::ExecutionMode::Search
            || self.engine.in_flight.is_some()
            || self.engine.boundary_work.is_some()
            || self.semantic_pending.is_some()
        {
            return Ok(std::ops::ControlFlow::Continue(()));
        }
        let mut position = self.clone();
        position.action_context.take();
        position.step_handles.take();
        position.rules_key.take();
        position.fast_rules_key.take();
        position.proof_rules_key.take();
        position.state_hash.take();
        position.actor.take();
        let command_number = position
            .next_command
            .checked_add(1)
            .ok_or(SimulationError::Rules)?;
        let final_command = position
            .next_command
            .checked_add(u64::from(steps))
            .ok_or(SimulationError::Rules)?;
        let remaining_after_announcement = work_budget.saturating_sub(steps.saturating_sub(1));
        position
            .engine
            .set_work_budget(remaining_after_announcement)
            .map_err(|_| SimulationError::WorkBudget)?;
        let meta = MagicCommandMeta {
            match_id: position.engine.match_id(),
            command_id: ClientCommandId(command_number),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: position.engine.state.revision,
            origin: CommandOrigin::Player,
        };
        let outcome = {
            let _suppress = crate::game::search_history::SuppressSearchEvents::enter();
            match run(&mut position.engine, meta) {
                Some(outcome) => outcome,
                None => return Ok(std::ops::ControlFlow::Continue(())),
            }
        };
        position.next_command = final_command;
        match outcome {
            MagicOutcome::WorkYield(_) | MagicOutcome::Rejected(_) => {
                Ok(std::ops::ControlFlow::Break(None))
            }
            MagicOutcome::Faulted(fault) => Err(SimulationError::RulesFault(fault)),
            _ => {
                if position.engine.in_flight.is_some() {
                    return Ok(std::ops::ControlFlow::Continue(()));
                }
                position.engine.discard_search_history();
                Ok(std::ops::ControlFlow::Break(Some((position, steps))))
            }
        }
    }
}

/// Continue with the stepwise path when fusion does not apply. A fused
/// decision can finish with a position or exhaust its work budget.
pub(super) type FusedDecision = std::ops::ControlFlow<Option<(HypotheticalPosition, u32)>>;

fn mix_fast_position_key(
    id: u64,
    planning_certified: bool,
    inert_hand: Option<PlayerId>,
    state_key: Hash256,
) -> Hash256 {
    use std::hash::Hasher;
    const SEEDS: [u64; 4] = [
        0x243f_6a88_85a3_08d3,
        0x1319_8a2e_0370_7344,
        0xa409_3822_299f_31d0,
        0x082e_fa98_ec4e_6c89,
    ];
    let mut out = [0_u8; 32];
    for (lane, seed) in SEEDS.iter().enumerate() {
        let mut h = crate::state::fast_hash::FastHasher::new(*seed);
        h.write_u64(id);
        h.write_u8(u8::from(planning_certified));
        if let Some(player) = inert_hand {
            h.write_u8(1);
            h.write_u32(player.0);
        } else {
            h.write_u8(0);
        }
        h.write(&state_key.0);
        out[lane * 8..(lane + 1) * 8].copy_from_slice(&h.finish().to_le_bytes());
    }
    Hash256(out)
}

/// Whether `action` is a part of a payment, which a hypothetical position
/// stages rather than submits.
pub(crate) const fn is_payment_part(action: &SimulationAction) -> bool {
    matches!(
        action.kind,
        SimulationActionKind::PaySource { .. }
            | SimulationActionKind::PaySpecial(_)
            | SimulationActionKind::SpendFloating(_)
            | SimulationActionKind::SacrificeForPayment(_)
            | SimulationActionKind::RemoveCounterForPayment(_)
    )
}

/// Scheduling uses production ownership. Only declaration windows need full
/// offers; ordinary priority and suspended choices have direct engine owners.
pub(super) fn decision_actor(engine: &MagicEngine) -> PlayerId {
    match decision_seat(engine) {
        Some(seat) => engine.authority_over(seat),
        None => projected_decision_actor(engine),
    }
}

/// The player whose decision the game waits for, when the flow names one.
fn decision_seat(engine: &MagicEngine) -> Option<PlayerId> {
    engine
        .in_flight
        .as_ref()
        .map(|action| action.decision_player)
        .or_else(|| engine.priority_holder())
        .or_else(|| declaring_player(engine))
}

/// The player whose decision this command makes, when the game names one. No
/// flow field names who assigns combat damage; the first source does.
pub(super) fn command_seat(
    engine: &MagicEngine,
    command: &crate::MagicCommand,
) -> Option<PlayerId> {
    decision_seat(engine).or_else(|| {
        let crate::MagicCommand::AssignCombatDamage { assignments } = command else {
            return None;
        };
        let combat = engine.active_flow().combat.as_ref()?;
        let source = assignments.first()?.source;
        engine
            .combat_damage_authorities(combat)
            .ok()?
            .get(&source)
            .copied()
    })
}

/// The player a combat declaration window belongs to, read from the flow
/// as the projection reads it: the active player declares attackers, the
/// blocker-control effect's player or the next defender declares blockers.
/// Nothing else is decided while
/// priority is unavailable at those stages, so no projection is needed to
/// name the actor.
fn declaring_player(engine: &MagicEngine) -> Option<PlayerId> {
    use crate::state::{CombatStage, PriorityState, StepKind};
    let flow = engine.active_flow();
    if !matches!(flow.priority, PriorityState::Unavailable) {
        return None;
    }
    let combat = flow.combat.as_ref()?;
    match (flow.turn.step?, combat.stage) {
        (StepKind::DeclareAttackers, CombatStage::Beginning) => engine.active_player(),
        (StepKind::DeclareBlockers, CombatStage::AttackersDeclared) => engine
            .next_block_declaration(combat)
            .map(|defender| crate::game::rule_query_effect::block_declarer(engine, defender)),
        (StepKind::FirstStrikeCombatDamage | StepKind::CombatDamage, CombatStage::Damage) => {
            let assigned = &combat.damage_step.as_ref()?.assignments;
            let authorities = engine.combat_damage_authorities(combat).ok()?;
            engine.players_in_apnap_order().into_iter().find(|player| {
                authorities.iter().any(|(source, authority)| {
                    authority == player
                        && !assigned.iter().any(|existing| existing.source == *source)
                })
            })
        }
        _ => None,
    }
}

/// The actor as the search projection offers it: the reference answer,
/// which [`declaring_player`] must agree with wherever it answers.
pub(super) fn projected_decision_actor(engine: &MagicEngine) -> PlayerId {
    // The admitted domain has only payment and object-group decisions.
    // Ask both production views: combat declaration can belong to a player
    // while ordinary priority is unavailable. The search view carries the
    // same offers and choices without the details a client reads.
    for player in engine.active_game().players.values().map(|p| p.id) {
        let view = engine.project_for_search(player);
        if view
            .payment
            .as_ref()
            .is_some_and(|choice| choice.authority == player)
            || view
                .object_group
                .as_ref()
                .is_some_and(|choice| choice.authority == player)
            || view
                .actions
                .iter()
                .any(|offer| offer.kind != crate::VisibleActionKind::Concede)
        {
            return player;
        }
    }
    engine.active_flow().turn.player.id()
}
