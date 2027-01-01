#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! Redacted-observation shadow hydration and belief search (`vizier-search`
//! `belief_mcts_steps` / `belief_minimax` + `ResidualEvaluator` + `SearchMemo`)
//! for `VizierBot`.
//!
//! Hydrates independent hypothesis `MagicEngine` worlds strictly from the
//! redacted `SeatObservation`, `BeliefTracker`, and `DeckPosterior` — never
//! consulting hidden opponent zones or host-private state.

use std::collections::{BTreeMap, BTreeSet};

use magic_table_botkit::client::{ChooseContext, GameStartInfo};
use magic_table_botkit::{BeliefTracker, DeckPosterior};
use magic_table_proto::decision::{AttackPick, BlockPick};
use magic_table_proto::{
    ActionCode, ActionOption, AnswerSpec, AttackTargetRef, AttackerConstraint, AttackerSpec,
    BlockerSpec, CardRef, ChoiceId, DecisionPurpose, DeckSpec, DisclosedDeck, KeywordInstance,
    ObjHandle, PermanentView, PhaseKind, PromptSpec, SeatId, SeatObservation, StepKind, TargetRef,
    TargetSlotPick, TargetSlotSpec, ZoneKind,
};
use vizier_content_magic::{CardDefId, CounterKind};
use vizier_core::{ActorId, CheckedI64, ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic::bot_search::{
    Deadline, DecisionPosition, MaterialEvaluator, SearchLimits, SearchMemo, belief_mcts_steps,
    belief_minimax,
};
use vizier_magic::state::{
    CardSubstrate, DefenderRef, ObjectReference, ObjectState, RegionPlacement, Representation,
};
use vizier_magic::{
    AnalysisHandle, AttackerDefender, CardPack, CommandOrigin, EditorAttachmentTarget,
    EditorSetupStart, EditorTurnBoundary, EditorZone, HypotheticalPosition, MagicCommand,
    MagicCommandMeta, MagicEngine, MagicOutcome, PinnedMatchDecks, PositionEdit, PositionSetup,
    SimulationAction, SimulationActionKind, SimulationDecision, SimulationTarget,
};

use crate::cards::VizierCardIndex;
use crate::events::zone_for_location;
use crate::handles::{player_to_seat, seat_to_player};
use crate::host::{VizierHostInitError, load_default_pack};

/// Search algorithm mode for [`VizierShadowSearch`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VizierBotMode {
    /// Step-horizon belief MCTS (`belief_mcts_steps`, default).
    #[default]
    Mcts,
    /// Belief minimax (`belief_minimax`).
    Minimax,
    /// Fast tactical heuristic only (no engine hydration or tree search).
    Heuristic,
}

/// Configuration for Vizier's native shadow belief search.
#[derive(Clone, Debug)]
pub struct VizierSearchOptions {
    /// Search mode (`mcts` default).
    pub mode: VizierBotMode,
    /// Maximum search nodes per decision (`SearchLimits::max_nodes`).
    pub sims: u64,
    /// Number of sampled hidden-information worlds (`1..=8`).
    pub worlds: usize,
    /// Per-decision wall-clock deadline in milliseconds.
    pub deadline_ms: u64,
    /// Maximum search depth (`SearchLimits::max_depth`).
    pub max_depth: u16,
    /// Deterministic RNG seed for posterior world sampling.
    pub seed: u64,
}

impl Default for VizierSearchOptions {
    fn default() -> Self {
        Self {
            mode: VizierBotMode::Mcts,
            sims: 250,
            worlds: 2,
            deadline_ms: 250,
            max_depth: 4,
            seed: 0x5649_5a49_4552_0001,
        }
    }
}

/// A planned target hint cached from a multi-step `SimulationDecision`.
#[derive(Clone, Debug)]
enum PlannedTargetHint {
    Player(SeatId),
    PermanentName(String),
}

struct HydratedWorld {
    position: HypotheticalPosition,
    wire_to_name: BTreeMap<ObjHandle, String>,
}

/// Stateful belief-search driver for `VizierBot`.
pub struct VizierShadowSearch {
    pack: CardPack,
    card_index: VizierCardIndex,
    evaluator: MaterialEvaluator,
    memo: SearchMemo,
    opts: VizierSearchOptions,
    own_seat: SeatId,
    own_deck: Option<DeckSpec>,
    other_decks: BTreeMap<SeatId, DisclosedDeck>,
    step_counter: u64,
    planned_targets: Vec<PlannedTargetHint>,
}

impl VizierShadowSearch {
    /// Loads the pinned Vizier playtest card pack once and initializes search state.
    ///
    /// # Errors
    /// Returns [`VizierHostInitError`] if the Vizier card pack cannot be loaded.
    pub fn new(opts: VizierSearchOptions) -> Result<Self, VizierHostInitError> {
        let pack = load_default_pack()?;
        let card_index = VizierCardIndex::from_pack(&pack);
        let evaluator = MaterialEvaluator::new(pack.clone());
        Ok(Self {
            pack,
            card_index,
            evaluator,
            memo: SearchMemo::default(),
            opts,
            own_seat: SeatId(0),
            own_deck: None,
            other_decks: BTreeMap::new(),
            step_counter: 0,
            planned_targets: Vec::new(),
        })
    }

    /// Resets per-game state on `game_start`.
    pub fn on_game_start(&mut self, info: &GameStartInfo) {
        self.own_seat = info.seat.unwrap_or(SeatId(0));
        self.own_deck.clone_from(&info.own_deck);
        self.other_decks = info.other_decks.clone();
        self.step_counter = 0;
        self.memo = SearchMemo::default();
        self.planned_targets.clear();
    }

    /// Clears any cached multi-step target plan (e.g., on cancellation/rejection).
    pub fn clear_plan(&mut self) {
        self.planned_targets.clear();
    }

    /// Attempts to answer a follow-up `SelectTargets` prompt using a target
    /// selected by the preceding search decision's multi-step plan.
    pub fn take_planned_targets(
        &mut self,
        obs: Option<&SeatObservation>,
        slots: &[TargetSlotSpec],
    ) -> Option<AnswerSpec> {
        if self.planned_targets.is_empty() {
            return None;
        }
        let hints = std::mem::take(&mut self.planned_targets);
        let mut out = Vec::with_capacity(slots.len());
        let mut hint_idx = 0usize;
        for slot in slots {
            let need = usize::try_from(slot.min.max(1).min(slot.max)).unwrap_or(1);
            let mut picks = Vec::with_capacity(need);
            for _ in 0..need {
                let hint = hints.get(hint_idx)?;
                hint_idx += 1;
                let matched = match hint {
                    PlannedTargetHint::Player(seat) => slot
                        .candidates
                        .iter()
                        .find(|c| c.target == TargetRef::Player { seat: *seat }),
                    PlannedTargetHint::PermanentName(name) => {
                        let o = obs?;
                        slot.candidates.iter().find(|c| match c.target {
                            TargetRef::Object { handle } => find_perm_name(o, handle)
                                .is_some_and(|n| n.eq_ignore_ascii_case(name)),
                            TargetRef::Player { .. } => false,
                        })
                    }
                }?;
                if picks.contains(&matched.choice_id) {
                    return None;
                }
                picks.push(matched.choice_id.clone());
            }
            out.push(TargetSlotPick {
                slot_id: slot.slot_id,
                picks,
            });
        }
        Some(AnswerSpec::Targets { slots: out })
    }

    /// Hydrates `K` redacted worlds and runs Vizier's native belief search.
    ///
    /// Returns `None` if the prompt/state falls outside 2-player hydrated
    /// coverage (e.g., multiplayer 3+ seats, non-empty complex stack, or cards
    /// outside the Vizier playtest pack), allowing the caller to fall back
    /// cleanly to its tactical heuristic.
    pub fn choose(
        &mut self,
        ctx: &ChooseContext<'_>,
        posteriors: &BTreeMap<SeatId, DeckPosterior>,
        rejected: &BTreeSet<ChoiceId>,
    ) -> Option<AnswerSpec> {
        if self.opts.mode == VizierBotMode::Heuristic {
            return None;
        }
        let obs = ctx.observation?;
        if obs.players.len() != 2 {
            return None;
        }
        // Only hydrate prompts that map cleanly to Vizier's root decision boundaries.
        let supported_prompt = match &ctx.prompt.spec {
            PromptSpec::SelectAction { .. } => {
                ctx.prompt.purpose == DecisionPurpose::Priority && obs.stack.is_empty()
            }
            PromptSpec::DeclareAttackers { .. } | PromptSpec::DeclareBlockers { .. } => true,
            PromptSpec::SelectTargets { .. }
            | PromptSpec::SelectModes { .. }
            | PromptSpec::ChooseNumber { .. }
            | PromptSpec::AssignAmounts { .. }
            | PromptSpec::SelectObjects { .. }
            | PromptSpec::ArrangeCards { .. }
            | PromptSpec::OrderObjects { .. }
            | PromptSpec::PayMana { .. }
            | PromptSpec::AssignCombatDamage { .. }
            | PromptSpec::ChooseValue { .. }
            | PromptSpec::MatchControl { .. } => false,
        };
        if !supported_prompt {
            return None;
        }

        let me = ctx.prompt.controller_seat;
        let me_pid = seat_to_player(me);
        self.step_counter = self.step_counter.saturating_add(1);

        let world_count = self.opts.worlds.clamp(1, 8);
        let mut hydrated = Vec::with_capacity(world_count);
        for w in 0..world_count {
            let world_seed = self
                .opts
                .seed
                .wrapping_add(self.step_counter.wrapping_mul(0x9e37_79b9))
                .wrapping_add((w as u64).wrapping_mul(0x517c_c1b7))
                ^ u64::from(obs.turn).wrapping_shl(16);
            if let Some(hw) = self.hydrate_world(obs, ctx, posteriors, me, world_seed) {
                hydrated.push(hw);
            }
        }
        if hydrated.is_empty() {
            return None;
        }

        let ref_world = hydrated[0].position.clone();
        let wire_to_name = hydrated[0].wire_to_name.clone();
        let decision_worlds: Vec<DecisionPosition> = hydrated
            .into_iter()
            .map(|hw| {
                DecisionPosition::new(hw.position)
                    .with_step_horizon()
                    .with_quick_order()
                    .sharing_memo(self.memo.clone())
            })
            .collect();

        let limits = SearchLimits {
            max_depth: self.opts.max_depth,
            max_nodes: self.opts.sims.max(16),
            max_rules_work: self.opts.sims.saturating_mul(600).max(20_000),
            work_per_transition: 2_000,
            actions_per_node: 48,
            table_entries: 4_096,
            deadline: Some(Deadline::after_ms(self.opts.deadline_ms.max(20))),
        };

        let report = match self.opts.mode {
            VizierBotMode::Mcts => {
                belief_mcts_steps(&decision_worlds, &self.evaluator, me_pid, limits, |pos| {
                    pos.position().clone()
                })
                .ok()?
            }
            VizierBotMode::Minimax => {
                belief_minimax(&decision_worlds, &self.evaluator, me_pid, limits).ok()?
            }
            VizierBotMode::Heuristic => return None,
        };

        let chosen = report.action.or(report.static_action)?;
        self.decode_decision(&chosen, &ref_world, obs, ctx, rejected, &wire_to_name)
    }

    fn resolve_card(&self, card: Option<&CardRef>) -> Option<CardDefId> {
        self.card_index.resolve(&self.pack, card?)
    }

    fn fallback_land_def(&self) -> Option<CardDefId> {
        self.pack
            .id_for_name("Plains")
            .or_else(|| self.pack.id_for_name("Forest"))
            .or_else(|| self.pack.id_for_name("Mountain"))
    }

    fn hydrate_world(
        &self,
        obs: &SeatObservation,
        ctx: &ChooseContext<'_>,
        posteriors: &BTreeMap<SeatId, DeckPosterior>,
        me: SeatId,
        world_seed: u64,
    ) -> Option<HydratedWorld> {
        let p0_seat = obs.players[0].seat;
        let p1_seat = obs.players[1].seat;
        let p0_pid = seat_to_player(p0_seat);
        let p1_pid = seat_to_player(p1_seat);
        let filler_def = self.fallback_land_def()?;

        let mut wire_to_name: BTreeMap<ObjHandle, String> = BTreeMap::new();
        let mut seat_cards: [Vec<CardDefId>; 2] = [Vec::new(), Vec::new()];
        let mut hidden_hands: [Vec<CardDefId>; 2] = [Vec::new(), Vec::new()];

        // Collect all visible non-token cards + belief-known / posterior-sampled
        // hidden cards for each seat (strictly redacted; zero hidden leaks).
        for (idx, pv) in obs.players.iter().enumerate() {
            let mut defs = Vec::new();
            for perm in &pv.battlefield {
                if perm.is_token {
                    // Tokens cannot be authored directly through PinnedMatchDecks;
                    // skip hydration when tokens affect combat/board topology.
                    return None;
                }
                let def = self.resolve_card(perm.card.as_ref())?;
                if let Some(name) = self.pack.name_for_definition(def) {
                    wire_to_name.insert(perm.handle, name.to_owned());
                }
                // Place under the card's owner (not controller if stolen).
                let owner_idx = usize::from(perm.owner == p1_seat);
                seat_cards[owner_idx].push(def);
            }
            if let Some(hand) = &pv.hand {
                for zo in hand {
                    let def = self.resolve_card(zo.card.as_ref())?;
                    if let Some(name) = self.pack.name_for_definition(def) {
                        wire_to_name.insert(zo.handle, name.to_owned());
                    }
                    defs.push(def);
                }
            } else {
                let sampled = self.sample_hidden_hand(
                    pv.seat,
                    pv.hand_count as usize,
                    ctx.belief,
                    posteriors,
                    world_seed ^ 0x1111,
                    filler_def,
                );
                defs.extend(sampled.iter().copied());
                hidden_hands[idx] = sampled;
            }
            for zo in &pv.graveyard {
                if let Some(def) = self.resolve_card(zo.card.as_ref()) {
                    defs.push(def);
                }
            }
            for zo in &pv.exile {
                if let Some(def) = self.resolve_card(zo.card.as_ref()) {
                    defs.push(def);
                }
            }
            let lib_n = (pv.library_count as usize).min(18);
            let lib_sampled =
                self.sample_library(pv.seat, lib_n, posteriors, world_seed ^ 0x2222, filler_def);
            // Put library remainder at bottom of deck (front of bottom-to-top vec).
            let mut combined = lib_sampled;
            combined.extend(defs);
            seat_cards[idx].extend(combined);
        }

        let decks = PinnedMatchDecks {
            main: [
                (p0_pid, std::mem::take(&mut seat_cards[0])),
                (p1_pid, std::mem::take(&mut seat_cards[1])),
            ],
            sideboards: [(p0_pid, Vec::new()), (p1_pid, Vec::new())],
        };

        let mut match_bytes = [0_u8; 16];
        match_bytes[..8].copy_from_slice(&world_seed.to_le_bytes());
        match_bytes[8..].copy_from_slice(&(world_seed ^ 0xa5a5_5a5a_f0f0_0f0f).to_le_bytes());
        if match_bytes == [0_u8; 16] {
            match_bytes[0] = 1;
        }
        let mut seed_bytes = [0_u8; 32];
        seed_bytes[..8].copy_from_slice(&world_seed.to_le_bytes());
        seed_bytes[8..16].copy_from_slice(&world_seed.rotate_left(17).to_le_bytes());

        let mut setup =
            PositionSetup::new(MatchId(match_bytes), seed_bytes, self.pack.clone(), decks).ok()?;

        let mut handle_to_oid: BTreeMap<ObjHandle, ObjectId> = BTreeMap::new();
        let mut pending_attachments: Vec<(ObjectId, ObjHandle)> = Vec::new();
        let mut attacking_handles: Vec<(ObjHandle, AttackTargetRef)> = Vec::new();

        // Stage every visible zone and permanent via PositionEdit.
        for (idx, pv) in obs.players.iter().enumerate() {
            let pid = seat_to_player(pv.seat);
            let mut life_edits = Vec::new();
            if pv.life != 20 {
                life_edits.push(PositionEdit::Life {
                    player: pid,
                    value: CheckedI64::from(i64::from(pv.life)),
                });
            }
            if let Some(&poison) = pv.counters.get("poison")
                && poison > 0
            {
                life_edits.push(PositionEdit::PlayerCounter {
                    player: pid,
                    counter: CounterKind::Poison,
                    value: CheckedI64::from(i64::from(poison)),
                });
            }
            if let Some(&energy) = pv.counters.get("energy")
                && energy > 0
            {
                life_edits.push(PositionEdit::PlayerCounter {
                    player: pid,
                    counter: CounterKind::Energy,
                    value: CheckedI64::from(i64::from(energy)),
                });
            }
            if !life_edits.is_empty() {
                let rev = setup.revision();
                setup.apply(rev, &life_edits).ok()?;
            }

            // Place battlefield permanents.
            for perm in &pv.battlefield {
                let def = self.resolve_card(perm.card.as_ref())?;
                let owner_pid = seat_to_player(perm.owner);
                let new_oid =
                    move_one_from_library(&mut setup, owner_pid, def, EditorZone::Battlefield)?;
                handle_to_oid.insert(perm.handle, new_oid);
                apply_permanent_edits(&mut setup, new_oid, perm, owner_pid)?;
                if let Some(TargetRef::Object { handle: att }) = perm.attached_to {
                    pending_attachments.push((new_oid, att));
                }
                if let Some(atk_tgt) = perm.attacking {
                    attacking_handles.push((perm.handle, atk_tgt));
                }
            }

            // Place visible hand or sampled hidden hand.
            if let Some(hand) = &pv.hand {
                for zo in hand {
                    let def = self.resolve_card(zo.card.as_ref())?;
                    let new_oid =
                        move_one_from_library(&mut setup, pid, def, EditorZone::Hand(pid))?;
                    handle_to_oid.insert(zo.handle, new_oid);
                }
            } else {
                for &def in &hidden_hands[idx] {
                    let _ = move_one_from_library(&mut setup, pid, def, EditorZone::Hand(pid))?;
                }
            }

            // Place graveyard and exile cards.
            for zo in &pv.graveyard {
                if let Some(def) = self.resolve_card(zo.card.as_ref()) {
                    let _ =
                        move_one_from_library(&mut setup, pid, def, EditorZone::Graveyard(pid))?;
                }
            }
            for zo in &pv.exile {
                if let Some(def) = self.resolve_card(zo.card.as_ref()) {
                    let _ = move_one_from_library(&mut setup, pid, def, EditorZone::Exile)?;
                }
            }
        }

        // Apply attachments after all battlefield objects exist.
        if !pending_attachments.is_empty() {
            let mut att_edits = Vec::new();
            for (aura_oid, target_h) in pending_attachments {
                if let Some(&target_oid) = handle_to_oid.get(&target_h) {
                    att_edits.push(PositionEdit::Attachment {
                        object: aura_oid,
                        target: Some(EditorAttachmentTarget::Object(target_oid)),
                    });
                }
            }
            if !att_edits.is_empty() {
                let rev = setup.revision();
                let _ = setup.apply(rev, &att_edits);
            }
        }

        let active_pid = seat_to_player(obs.active_seat);
        let me_pid = seat_to_player(me);
        let boundary = map_turn_boundary(obs, &ctx.prompt.spec);
        let rev = setup.revision();
        let mut engine = setup
            .validate(
                rev,
                EditorSetupStart::Position {
                    player: active_pid,
                    boundary,
                },
            )
            .ok()?;

        align_shadow_actor(
            &mut engine,
            &ctx.prompt.spec,
            active_pid,
            me_pid,
            &attacking_handles,
            &handle_to_oid,
        )?;

        let position = HypotheticalPosition::from_engine(engine);
        if position.actor() != me_pid {
            return None;
        }
        Some(HydratedWorld {
            position,
            wire_to_name,
        })
    }

    fn sample_hidden_hand(
        &self,
        seat: SeatId,
        hand_count: usize,
        belief: &BeliefTracker,
        posteriors: &BTreeMap<SeatId, DeckPosterior>,
        seed: u64,
        filler: CardDefId,
    ) -> Vec<CardDefId> {
        let mut out = Vec::with_capacity(hand_count);
        if let Some(sb) = belief.seat_belief(seat) {
            for kc in &sb.known_hand_cards {
                if out.len() >= hand_count {
                    break;
                }
                if let Some(def) = self.resolve_card(Some(kc)) {
                    out.push(def);
                }
            }
        }
        let rem = hand_count.saturating_sub(out.len());
        if rem > 0 {
            let sampled = posteriors
                .get(&seat)
                .map(|p| p.sample_unknown_cards(seed, rem))
                .unwrap_or_default();
            for i in 0..rem {
                let def = sampled
                    .get(i)
                    .and_then(|c| self.resolve_card(Some(c)))
                    .unwrap_or(filler);
                out.push(def);
            }
        }
        out
    }

    fn sample_library(
        &self,
        seat: SeatId,
        count: usize,
        posteriors: &BTreeMap<SeatId, DeckPosterior>,
        seed: u64,
        filler: CardDefId,
    ) -> Vec<CardDefId> {
        if count == 0 {
            return Vec::new();
        }
        let sampled = posteriors
            .get(&seat)
            .map(|p| p.sample_unknown_cards(seed, count))
            .unwrap_or_default();
        (0..count)
            .map(|i| {
                sampled
                    .get(i)
                    .and_then(|c| self.resolve_card(Some(c)))
                    .unwrap_or(filler)
            })
            .collect()
    }

    fn decode_decision(
        &mut self,
        decision: &SimulationDecision,
        world: &HypotheticalPosition,
        obs: &SeatObservation,
        ctx: &ChooseContext<'_>,
        rejected: &BTreeSet<ChoiceId>,
        wire_to_name: &BTreeMap<ObjHandle, String>,
    ) -> Option<AnswerSpec> {
        let first = decision.steps.first()?;
        self.planned_targets = extract_planned_targets(&decision.steps[1..], world);

        match &ctx.prompt.spec {
            PromptSpec::SelectAction { options } => {
                decode_action_step(first, world, options, rejected, wire_to_name)
            }
            PromptSpec::DeclareAttackers { attackers, .. } => {
                decode_attackers_step(first, world, attackers, wire_to_name)
            }
            PromptSpec::DeclareBlockers {
                blockers,
                attacker_constraints,
            } => decode_blockers_step(
                first,
                world,
                obs,
                blockers,
                attacker_constraints,
                wire_to_name,
            ),
            PromptSpec::SelectTargets { .. }
            | PromptSpec::SelectModes { .. }
            | PromptSpec::ChooseNumber { .. }
            | PromptSpec::AssignAmounts { .. }
            | PromptSpec::SelectObjects { .. }
            | PromptSpec::ArrangeCards { .. }
            | PromptSpec::OrderObjects { .. }
            | PromptSpec::PayMana { .. }
            | PromptSpec::AssignCombatDamage { .. }
            | PromptSpec::ChooseValue { .. }
            | PromptSpec::MatchControl { .. } => None,
        }
    }
}

fn align_shadow_actor(
    engine: &mut MagicEngine,
    spec: &PromptSpec,
    active_pid: PlayerId,
    me_pid: PlayerId,
    attacking_handles: &[(ObjHandle, AttackTargetRef)],
    handle_to_oid: &BTreeMap<ObjHandle, ObjectId>,
) -> Option<()> {
    match spec {
        PromptSpec::SelectAction { .. } if active_pid != me_pid => {
            let _ = submit_shadow_command(engine, active_pid, 1, MagicCommand::PassPriority);
            Some(())
        }
        PromptSpec::DeclareBlockers { .. } => {
            let mut atk_oids = Vec::new();
            let mut atk_defs = Vec::new();
            for (ah, tgt) in attacking_handles {
                if let Some(&oid) = handle_to_oid.get(ah) {
                    atk_oids.push(oid);
                    let defender = match tgt {
                        AttackTargetRef::Player { seat } => {
                            DefenderRef::Player(seat_to_player(*seat))
                        }
                        AttackTargetRef::Planeswalker { handle } => handle_to_oid
                            .get(handle)
                            .copied()
                            .map_or(DefenderRef::Player(me_pid), |id| {
                                DefenderRef::Planeswalker(ObjectReference::Live(id))
                            }),
                        AttackTargetRef::Battle { handle } => handle_to_oid
                            .get(handle)
                            .copied()
                            .map_or(DefenderRef::Player(me_pid), |id| {
                                DefenderRef::Battle(ObjectReference::Live(id))
                            }),
                    };
                    atk_defs.push(AttackerDefender {
                        attacker: oid,
                        defender,
                    });
                }
            }
            if atk_oids.is_empty() {
                return None;
            }
            let cmd = MagicCommand::DeclareAttackers {
                attacker_defenders: atk_defs,
                attackers: atk_oids,
                defender: me_pid,
                bands: Vec::new(),
            };
            submit_shadow_command(engine, active_pid, 1, cmd)
        }
        PromptSpec::SelectAction { .. }
        | PromptSpec::DeclareAttackers { .. }
        | PromptSpec::SelectTargets { .. }
        | PromptSpec::SelectModes { .. }
        | PromptSpec::ChooseNumber { .. }
        | PromptSpec::AssignAmounts { .. }
        | PromptSpec::SelectObjects { .. }
        | PromptSpec::ArrangeCards { .. }
        | PromptSpec::OrderObjects { .. }
        | PromptSpec::PayMana { .. }
        | PromptSpec::AssignCombatDamage { .. }
        | PromptSpec::ChooseValue { .. }
        | PromptSpec::MatchControl { .. } => Some(()),
    }
}

fn object_card_def(obj: &ObjectState) -> Option<CardDefId> {
    match &obj.representation {
        Representation::CardLike(card_like) => match &card_like.substrate {
            CardSubstrate::Components { definition, .. }
            | CardSubstrate::Virtual { definition, .. } => Some(*definition),
            CardSubstrate::Opaque { .. } | CardSubstrate::Token { .. } => None,
        },
        Representation::Ability { .. }
        | Representation::InherentAbility(_)
        | Representation::Emblem { .. } => None,
    }
}

fn objects_in_editor_zone(engine: &MagicEngine, destination: EditorZone) -> Vec<ObjectId> {
    let want = match destination {
        EditorZone::Battlefield => (ZoneKind::Battlefield, None),
        EditorZone::Exile => (ZoneKind::Exile, None),
        EditorZone::Hand(p) => (ZoneKind::Hand, Some(player_to_seat(p))),
        EditorZone::Graveyard(p) => (ZoneKind::Graveyard, Some(player_to_seat(p))),
        EditorZone::Library(p) => (ZoneKind::Library, Some(player_to_seat(p))),
    };
    let game_id = engine.state().active_game_id();
    engine
        .state()
        .objects_in_game(game_id)
        .filter(|(_, obj)| zone_for_location(engine, obj.location) == want)
        .map(|(oid, _)| oid)
        .collect()
}

fn move_one_from_library(
    setup: &mut PositionSetup,
    owner: PlayerId,
    def: CardDefId,
    destination: EditorZone,
) -> Option<ObjectId> {
    let owner_seat = player_to_seat(owner);
    let game_id = setup.engine().state().active_game_id();
    let src_oid = setup
        .engine()
        .state()
        .objects_in_game(game_id)
        .find(|(_, obj)| {
            zone_for_location(setup.engine(), obj.location) == (ZoneKind::Library, Some(owner_seat))
                && object_card_def(obj) == Some(def)
        })
        .map(|(oid, _)| oid)?;
    let before: BTreeSet<ObjectId> = objects_in_editor_zone(setup.engine(), destination)
        .into_iter()
        .collect();
    let rev = setup.revision();
    setup
        .apply(
            rev,
            &[PositionEdit::Move {
                object: src_oid,
                destination,
                placement: RegionPlacement::Top,
            }],
        )
        .ok()?;
    let after = objects_in_editor_zone(setup.engine(), destination);
    after
        .iter()
        .copied()
        .find(|oid| !before.contains(oid))
        .or_else(|| after.last().copied())
}

fn apply_permanent_edits(
    setup: &mut PositionSetup,
    oid: ObjectId,
    perm: &PermanentView,
    owner_pid: PlayerId,
) -> Option<()> {
    let mut edits = Vec::new();
    let ctrl_pid = seat_to_player(perm.controller);
    if ctrl_pid != owner_pid {
        edits.push(PositionEdit::Controller {
            object: oid,
            player: ctrl_pid,
        });
    }
    if perm.tapped {
        edits.push(PositionEdit::Tapped {
            object: oid,
            value: true,
        });
    }
    if perm.damage_marked > 0 {
        edits.push(PositionEdit::MarkedDamage {
            object: oid,
            value: CheckedI64::from(i64::from(perm.damage_marked)),
        });
    }
    for (k, &cnt) in &perm.counters {
        if cnt == 0 {
            continue;
        }
        let kind = match k.as_str() {
            "+1/+1" => Some(CounterKind::PlusOnePlusOne),
            "-1/-1" => Some(CounterKind::MinusOneMinusOne),
            "loyalty" => Some(CounterKind::Loyalty),
            _ => None,
        };
        if let Some(counter) = kind {
            edits.push(PositionEdit::ObjectCounter {
                object: oid,
                counter,
                value: CheckedI64::from(i64::from(cnt)),
            });
        }
    }
    if !edits.is_empty() {
        let rev = setup.revision();
        setup.apply(rev, &edits).ok()?;
    }
    Some(())
}

fn map_turn_boundary(obs: &SeatObservation, spec: &PromptSpec) -> EditorTurnBoundary {
    match spec {
        PromptSpec::DeclareAttackers { .. } | PromptSpec::DeclareBlockers { .. } => {
            return EditorTurnBoundary::DeclareAttackers;
        }
        PromptSpec::SelectAction { .. }
        | PromptSpec::SelectTargets { .. }
        | PromptSpec::SelectModes { .. }
        | PromptSpec::ChooseNumber { .. }
        | PromptSpec::AssignAmounts { .. }
        | PromptSpec::SelectObjects { .. }
        | PromptSpec::ArrangeCards { .. }
        | PromptSpec::OrderObjects { .. }
        | PromptSpec::PayMana { .. }
        | PromptSpec::AssignCombatDamage { .. }
        | PromptSpec::ChooseValue { .. }
        | PromptSpec::MatchControl { .. } => {}
    }
    match (obs.phase, obs.step) {
        (PhaseKind::Beginning, StepKind::Untap | StepKind::Upkeep) => EditorTurnBoundary::Upkeep,
        (PhaseKind::Beginning, StepKind::Draw) => EditorTurnBoundary::Draw,
        (PhaseKind::PrecombatMain, _) => EditorTurnBoundary::PrecombatMain,
        (PhaseKind::Combat, StepKind::BeginCombat) => EditorTurnBoundary::BeginningOfCombat,
        (PhaseKind::Combat, StepKind::DeclareAttackers) => EditorTurnBoundary::DeclareAttackers,
        (PhaseKind::Combat, StepKind::DeclareBlockers) => EditorTurnBoundary::DeclareBlockers,
        (PhaseKind::Combat, StepKind::FirstStrikeCombatDamage) => {
            EditorTurnBoundary::FirstStrikeCombatDamage
        }
        (PhaseKind::Combat, StepKind::CombatDamage) => EditorTurnBoundary::CombatDamage,
        (PhaseKind::Combat, StepKind::EndCombat) => EditorTurnBoundary::EndOfCombat,
        (PhaseKind::PostcombatMain, _) => EditorTurnBoundary::PostcombatMain,
        (PhaseKind::Ending, _) => EditorTurnBoundary::End,
        (PhaseKind::Pregame | PhaseKind::Beginning | PhaseKind::Combat, _) => {
            EditorTurnBoundary::PrecombatMain
        }
    }
}

fn submit_shadow_command(
    engine: &mut MagicEngine,
    player: PlayerId,
    cmd_id: u64,
    command: MagicCommand,
) -> Option<()> {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(cmd_id),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    let outcome = engine.submit(meta, command);
    match outcome {
        MagicOutcome::Committed(_) => Some(()),
        MagicOutcome::Rejected(_)
        | MagicOutcome::Faulted(_)
        | MagicOutcome::DecisionAborted
        | MagicOutcome::WorkYield(_)
        | MagicOutcome::SuspendedValueChoice(_)
        | MagicOutcome::SuspendedVariables(_)
        | MagicOutcome::SuspendedModes(_)
        | MagicOutcome::Suspended(_)
        | MagicOutcome::SuspendedObjectChoice(_)
        | MagicOutcome::SuspendedTapState(_)
        | MagicOutcome::SuspendedBasicLandType(_)
        | MagicOutcome::SuspendedTextWord(_)
        | MagicOutcome::SuspendedManaAbility(_)
        | MagicOutcome::SuspendedDamageOrder(_)
        | MagicOutcome::SuspendedReplacement(_)
        | MagicOutcome::SuspendedObjectGroup(_)
        | MagicOutcome::SuspendedProliferate(_)
        | MagicOutcome::SuspendedVenture(_)
        | MagicOutcome::SuspendedComponent(_)
        | MagicOutcome::SuspendedDiscardPlacement(_)
        | MagicOutcome::SuspendedPayment(_) => None,
    }
}

fn extract_planned_targets(
    steps: &[SimulationAction],
    world: &HypotheticalPosition,
) -> Vec<PlannedTargetHint> {
    let mut out = Vec::new();
    for step in steps {
        match &step.kind {
            SimulationActionKind::ChooseTarget(t) => {
                if let Some(hint) = target_to_hint(t, world) {
                    out.push(hint);
                }
            }
            SimulationActionKind::ChooseTargets(groups) => {
                for group in groups {
                    for t in &group.targets {
                        if let Some(hint) = target_to_hint(t, world) {
                            out.push(hint);
                        }
                    }
                }
            }
            SimulationActionKind::ChooseStartingPlayer { .. }
            | SimulationActionKind::Keep
            | SimulationActionKind::Mulligan
            | SimulationActionKind::PlayLand(_)
            | SimulationActionKind::Cast(_)
            | SimulationActionKind::PlayBackFace(_)
            | SimulationActionKind::Attack { .. }
            | SimulationActionKind::Block(_)
            | SimulationActionKind::Damage(_)
            | SimulationActionKind::SelectCards(_)
            | SimulationActionKind::ChooseDiscardPlacement(_)
            | SimulationActionKind::PaySource { .. }
            | SimulationActionKind::PaySpecial(_)
            | SimulationActionKind::ActivateSpecialMana(_)
            | SimulationActionKind::CommitPayment
            | SimulationActionKind::SpendFloating(_)
            | SimulationActionKind::CancelPayment
            | SimulationActionKind::PayAlternativeLife
            | SimulationActionKind::Bargain
            | SimulationActionKind::Teamwork
            | SimulationActionKind::Kick
            | SimulationActionKind::KickSecond
            | SimulationActionKind::Replicate(_)
            | SimulationActionKind::Buyback
            | SimulationActionKind::Splice { .. }
            | SimulationActionKind::Pay(_)
            | SimulationActionKind::ActivateMana { .. }
            | SimulationActionKind::ActivateAbility { .. }
            | SimulationActionKind::CancelTarget
            | SimulationActionKind::ChooseVariables(_)
            | SimulationActionKind::ChooseModes(_)
            | SimulationActionKind::ChooseObject(_)
            | SimulationActionKind::ChooseProliferate { .. }
            | SimulationActionKind::ChooseComponent(_)
            | SimulationActionKind::ChooseManaAbility { .. }
            | SimulationActionKind::SacrificeForPayment(_)
            | SimulationActionKind::RemoveCounterForPayment(_)
            | SimulationActionKind::ChooseTappedState { .. }
            | SimulationActionKind::ChooseBasicLandType(_)
            | SimulationActionKind::ChooseVenture(_)
            | SimulationActionKind::ChooseBoolean(_)
            | SimulationActionKind::ChooseScalar(_)
            | SimulationActionKind::ChooseTextWord { .. }
            | SimulationActionKind::ChooseDamageInterception(_)
            | SimulationActionKind::ChooseReplacement(_)
            | SimulationActionKind::OrderTriggers(_)
            | SimulationActionKind::CancelChoice
            | SimulationActionKind::Pass => {}
        }
    }
    out
}

fn target_to_hint(
    target: &SimulationTarget,
    world: &HypotheticalPosition,
) -> Option<PlannedTargetHint> {
    match target {
        SimulationTarget::Player(pid) => Some(PlannedTargetHint::Player(player_to_seat(*pid))),
        SimulationTarget::Card(ah) => world.card_name(*ah).map(PlannedTargetHint::PermanentName),
    }
}

fn decode_action_step(
    step: &SimulationAction,
    world: &HypotheticalPosition,
    options: &[ActionOption],
    rejected: &BTreeSet<ChoiceId>,
    wire_to_name: &BTreeMap<ObjHandle, String>,
) -> Option<AnswerSpec> {
    let avail = |o: &&ActionOption| !rejected.contains(&o.choice_id);
    let find_by_action_and_handle =
        |code: ActionCode, ah: AnalysisHandle| -> Option<&ActionOption> {
            let name = world.card_name(ah)?;
            options.iter().filter(avail).find(|o| {
                o.semantic.action == Some(code)
                    && o.semantic
                        .source_handle
                        .and_then(|h| wire_to_name.get(&h))
                        .is_some_and(|n| n.eq_ignore_ascii_case(&name))
            })
        };

    let matched = match &step.kind {
        SimulationActionKind::Pass => options
            .iter()
            .filter(avail)
            .find(|o| o.semantic.action == Some(ActionCode::PassPriority)),
        SimulationActionKind::PlayLand(ah) => find_by_action_and_handle(ActionCode::PlayLand, *ah),
        SimulationActionKind::Cast(ah) | SimulationActionKind::PlayBackFace(ah) => {
            find_by_action_and_handle(ActionCode::CastSpell, *ah)
        }
        SimulationActionKind::ActivateAbility { source, ordinal } => {
            let name = world.card_name(*source)?;
            options
                .iter()
                .filter(avail)
                .find(|o| {
                    o.semantic.action == Some(ActionCode::ActivateAbility)
                        && o.semantic
                            .source_handle
                            .and_then(|h| wire_to_name.get(&h))
                            .is_some_and(|n| n.eq_ignore_ascii_case(&name))
                        && (o.semantic.ability_ordinal.is_none()
                            || o.semantic.ability_ordinal == Some(*ordinal))
                })
                .or_else(|| find_by_action_and_handle(ActionCode::ActivateAbility, *source))
        }
        SimulationActionKind::ActivateMana { source, .. } => {
            find_by_action_and_handle(ActionCode::ActivateManaAbility, *source)
        }
        SimulationActionKind::Keep | SimulationActionKind::ChooseBoolean(true) => {
            options.iter().filter(avail).find(|o| {
                o.semantic.action == Some(ActionCode::Accept)
                    || o.semantic.boolean_value == Some(true)
            })
        }
        SimulationActionKind::Mulligan | SimulationActionKind::ChooseBoolean(false) => {
            options.iter().filter(avail).find(|o| {
                o.semantic.action == Some(ActionCode::Decline)
                    || o.semantic.boolean_value == Some(false)
            })
        }
        SimulationActionKind::ChooseStartingPlayer { on_play } => {
            let code = if *on_play {
                ActionCode::PlayFirst
            } else {
                ActionCode::DrawFirst
            };
            options
                .iter()
                .filter(avail)
                .find(|o| o.semantic.action == Some(code))
        }
        SimulationActionKind::Attack { .. }
        | SimulationActionKind::Block(_)
        | SimulationActionKind::Damage(_)
        | SimulationActionKind::SelectCards(_)
        | SimulationActionKind::ChooseDiscardPlacement(_)
        | SimulationActionKind::PaySource { .. }
        | SimulationActionKind::PaySpecial(_)
        | SimulationActionKind::ActivateSpecialMana(_)
        | SimulationActionKind::CommitPayment
        | SimulationActionKind::SpendFloating(_)
        | SimulationActionKind::CancelPayment
        | SimulationActionKind::PayAlternativeLife
        | SimulationActionKind::Bargain
        | SimulationActionKind::Teamwork
        | SimulationActionKind::Kick
        | SimulationActionKind::KickSecond
        | SimulationActionKind::Replicate(_)
        | SimulationActionKind::Buyback
        | SimulationActionKind::Splice { .. }
        | SimulationActionKind::Pay(_)
        | SimulationActionKind::ChooseTarget(_)
        | SimulationActionKind::ChooseTargets(_)
        | SimulationActionKind::CancelTarget
        | SimulationActionKind::ChooseVariables(_)
        | SimulationActionKind::ChooseModes(_)
        | SimulationActionKind::ChooseObject(_)
        | SimulationActionKind::ChooseProliferate { .. }
        | SimulationActionKind::ChooseComponent(_)
        | SimulationActionKind::ChooseManaAbility { .. }
        | SimulationActionKind::SacrificeForPayment(_)
        | SimulationActionKind::RemoveCounterForPayment(_)
        | SimulationActionKind::ChooseTappedState { .. }
        | SimulationActionKind::ChooseBasicLandType(_)
        | SimulationActionKind::ChooseVenture(_)
        | SimulationActionKind::ChooseScalar(_)
        | SimulationActionKind::ChooseTextWord { .. }
        | SimulationActionKind::ChooseDamageInterception(_)
        | SimulationActionKind::ChooseReplacement(_)
        | SimulationActionKind::OrderTriggers(_)
        | SimulationActionKind::CancelChoice => None,
    }?;

    Some(AnswerSpec::Choose {
        choice_id: matched.choice_id.clone(),
    })
}

fn decode_attackers_step(
    step: &SimulationAction,
    world: &HypotheticalPosition,
    specs: &[AttackerSpec],
    wire_to_name: &BTreeMap<ObjHandle, String>,
) -> Option<AnswerSpec> {
    let SimulationActionKind::Attack {
        attacker_defenders,
        attackers,
        defender,
    } = &step.kind
    else {
        return None;
    };

    let mut used = BTreeSet::new();
    let mut picks = Vec::new();
    let pairs: Vec<(AnalysisHandle, AttackTargetRef)> = if attacker_defenders.is_empty() {
        let def_ref = AttackTargetRef::Player {
            seat: player_to_seat(*defender),
        };
        attackers.iter().map(|&ah| (ah, def_ref)).collect()
    } else {
        attacker_defenders
            .iter()
            .filter_map(|(ah, tgt)| {
                let target_ref = match tgt {
                    SimulationTarget::Player(pid) => AttackTargetRef::Player {
                        seat: player_to_seat(*pid),
                    },
                    SimulationTarget::Card(th) => {
                        let tname = world.card_name(*th)?;
                        let h = wire_to_name
                            .iter()
                            .find(|(_, n)| n.eq_ignore_ascii_case(&tname))
                            .map(|(&h, _)| h)?;
                        AttackTargetRef::Planeswalker { handle: h }
                    }
                };
                Some((*ah, target_ref))
            })
            .collect()
    };

    for (ah, desired_target) in pairs {
        let Some(name) = world.card_name(ah) else {
            continue;
        };
        if let Some(spec) = specs.iter().find(|s| {
            !used.contains(&s.attacker)
                && wire_to_name
                    .get(&s.attacker)
                    .is_some_and(|n| n.eq_ignore_ascii_case(&name))
        }) {
            let target = spec
                .targets
                .iter()
                .find(|t| t.target == desired_target)
                .or_else(|| spec.targets.first())
                .map(|t| t.target);
            if let Some(target) = target {
                used.insert(spec.attacker);
                picks.push(AttackPick {
                    attacker: spec.attacker,
                    target,
                });
            }
        }
    }

    for spec in specs {
        if spec.must_attack
            && !used.contains(&spec.attacker)
            && let Some(first) = spec.targets.first()
        {
            picks.push(AttackPick {
                attacker: spec.attacker,
                target: first.target,
            });
        }
    }

    Some(AnswerSpec::Attackers {
        attacks: picks,
        bands: Vec::new(),
    })
}

fn decode_blockers_step(
    step: &SimulationAction,
    world: &HypotheticalPosition,
    obs: &SeatObservation,
    specs: &[BlockerSpec],
    constraints: &[AttackerConstraint],
    wire_to_name: &BTreeMap<ObjHandle, String>,
) -> Option<AnswerSpec> {
    let SimulationActionKind::Block(pairs) = &step.kind else {
        return None;
    };

    let mut used_blockers = BTreeSet::new();
    let mut by_blocker: BTreeMap<ObjHandle, Vec<ObjHandle>> = BTreeMap::new();
    for &(blk_ah, atk_ah) in pairs {
        let (Some(bname), Some(aname)) = (world.card_name(blk_ah), world.card_name(atk_ah)) else {
            continue;
        };
        let Some(spec) = specs.iter().find(|s| {
            !used_blockers.contains(&s.blocker)
                && wire_to_name
                    .get(&s.blocker)
                    .is_some_and(|n| n.eq_ignore_ascii_case(&bname))
        }) else {
            continue;
        };
        let Some(&ah) = spec.valid_attackers.iter().find(|&&vh| {
            wire_to_name
                .get(&vh)
                .is_some_and(|n| n.eq_ignore_ascii_case(&aname))
        }) else {
            continue;
        };
        used_blockers.insert(spec.blocker);
        by_blocker.entry(spec.blocker).or_default().push(ah);
    }

    // Post-validate Menace / min_blockers_if_blocked.
    let mut atk_counts: BTreeMap<ObjHandle, u32> = BTreeMap::new();
    for atks in by_blocker.values() {
        for &ah in atks {
            *atk_counts.entry(ah).or_insert(0) += 1;
        }
    }
    let min_req = |ah: ObjHandle| -> u32 {
        let from_c = constraints
            .iter()
            .find(|c| c.attacker == ah)
            .map_or(1, |c| c.min_blockers_if_blocked.max(1));
        let has_menace = obs
            .players
            .iter()
            .flat_map(|p| p.battlefield.iter())
            .find(|p| p.handle == ah)
            .is_some_and(|p| {
                p.derived.keywords.iter().any(|k| match k {
                    KeywordInstance::Simple { name }
                    | KeywordInstance::WithCost { name, .. }
                    | KeywordInstance::WithQuality { name, .. }
                    | KeywordInstance::WithAmount { name, .. } => {
                        name.eq_ignore_ascii_case("menace")
                    }
                })
            });
        if has_menace { from_c.max(2) } else { from_c }
    };

    let blocks = by_blocker
        .into_iter()
        .filter_map(|(blocker, atks)| {
            let valid: Vec<ObjHandle> = atks
                .into_iter()
                .filter(|&ah| atk_counts.get(&ah).copied().unwrap_or(0) >= min_req(ah))
                .collect();
            (!valid.is_empty()).then_some(BlockPick {
                blocker,
                attackers: valid,
            })
        })
        .collect();
    Some(AnswerSpec::Blockers { blocks })
}

fn find_perm_name(obs: &SeatObservation, handle: ObjHandle) -> Option<&str> {
    obs.players
        .iter()
        .flat_map(|p| p.battlefield.iter())
        .find(|perm| perm.handle == handle)
        .and_then(|perm| perm.card.as_ref())
        .map(|c| c.face_name.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::VizierTableHost;
    use magic_table_proto::{
        ClockSnapshot, CombatDamageMode, DecisionAnswer, DeckCardEntry, DeckDisclosure,
        HostToRunnerMessage, ManaMode, RunnerToHostMessage, StreamCursor, TimeControl,
    };

    fn test_deck() -> DeckSpec {
        DeckSpec {
            main: vec![
                DeckCardEntry {
                    card: CardRef::normal("Mountain", None),
                    count: 24,
                },
                DeckCardEntry {
                    card: CardRef::normal("Lightning Bolt", None),
                    count: 4,
                },
                DeckCardEntry {
                    card: CardRef::normal("Goblin Guide", None),
                    count: 4,
                },
                DeckCardEntry {
                    card: CardRef::normal("Grizzly Bears", None),
                    count: 4,
                },
                DeckCardEntry {
                    card: CardRef::normal("Forest", None),
                    count: 24,
                },
            ],
            sideboard: Vec::new(),
            commanders: Vec::new(),
            companion: None,
        }
    }

    #[test]
    fn redacted_hydration_runs_belief_mcts_without_hidden_leakage() {
        let mut host = VizierTableHost::new().expect("vizier host should initialize");
        let deck = test_deck();
        let mut msg = host.handle(RunnerToHostMessage::NewGame {
            game_id: "shadow-test".to_owned(),
            host_seed: 77,
            format: "freeform".to_owned(),
            decks: vec![deck.clone(), deck.clone()],
            starting_life: 20,
            mana_mode: ManaMode::EngineAutopay,
            combat_damage_mode: CombatDamageMode::AutoDefaultLethal,
            emit_public_view: false,
        });

        let mut search = VizierShadowSearch::new(VizierSearchOptions {
            mode: VizierBotMode::Mcts,
            sims: 48,
            worlds: 2,
            deadline_ms: 500,
            max_depth: 2,
            seed: 42,
        })
        .expect("vizier shadow search should initialize");
        let info = GameStartInfo {
            game_id: "shadow-test".to_owned(),
            seat: Some(SeatId(0)),
            num_seats: 2,
            format: "freeform".to_owned(),
            deck_disclosure: DeckDisclosure::Open,
            time_control: TimeControl {
                bank_ms: 60_000,
                increment_ms: 0,
                max_decision_ms: 10_000,
                network_grace_ms: 0,
                reconnect_grace_ms: 0,
            },
            bot_seed: 42,
            own_deck: Some(deck.clone()),
            other_decks: BTreeMap::from([(SeatId(1), DisclosedDeck::Exact { deck })]),
        };
        search.on_game_start(&info);

        // Advance through pregame play/draw + mulligans until first main-phase Priority prompt.
        let mut checked_priority = false;
        for _ in 0..16 {
            let HostToRunnerMessage::StepResult {
                seat_views,
                prompts,
                ..
            } = msg
            else {
                break;
            };
            let Some(prompt) = prompts.first() else {
                break;
            };
            let seat = prompt.controller_seat;
            let obs = &seat_views
                .get(&seat)
                .expect("seat observation present")
                .observation;

            if prompt.purpose == DecisionPurpose::Priority && seat == SeatId(0) {
                // Verify opponent hand is strictly redacted (`None`) before calling search.
                assert!(obs.players[1].hand.is_none());
                let belief = BeliefTracker::new(Some(SeatId(0)), 2);
                let mut posteriors = BTreeMap::new();
                for (&s, disclosed) in &info.other_decks {
                    posteriors.insert(s, DeckPosterior::from_disclosed(s, disclosed, None));
                }
                let cursor = StreamCursor {
                    viewer: Some(SeatId(0)),
                    prev_seq: 0,
                    seq: 0,
                    digest: "sha256:genesis".to_owned(),
                };
                let ctx = ChooseContext {
                    game_id: "shadow-test",
                    clock: ClockSnapshot {
                        remaining_bank_ms: 60_000,
                        max_decision_ms: 10_000,
                    },
                    cursor: &cursor,
                    events: &[],
                    observation: Some(obs),
                    prompt,
                    belief: &belief,
                };
                let ans = search.choose(&ctx, &posteriors, &BTreeSet::new());
                assert!(
                    ans.is_some(),
                    "belief_mcts_steps should produce a legal priority action"
                );
                checked_priority = true;
                break;
            }

            // Accept opening keep / play first.
            let PromptSpec::SelectAction { options } = &prompt.spec else {
                break;
            };
            let choice_id = options
                .iter()
                .find(|o| {
                    o.semantic.action == Some(ActionCode::Accept)
                        || o.semantic.action == Some(ActionCode::PlayFirst)
                        || o.semantic.boolean_value == Some(true)
                })
                .unwrap_or(&options[0])
                .choice_id
                .clone();
            msg = host.handle(RunnerToHostMessage::Step {
                game_id: "shadow-test".to_owned(),
                actor_seat: seat,
                answer: DecisionAnswer::Submit {
                    interaction_id: prompt.interaction_id.clone(),
                    payload: AnswerSpec::Choose { choice_id },
                },
            });
        }
        assert!(
            checked_priority,
            "should have reached turn 1 priority for seat 0"
        );
    }
}
