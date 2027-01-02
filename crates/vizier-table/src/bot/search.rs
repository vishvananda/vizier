//! Search over worlds that fit what the seat knows.
//!
//! Each world is an engine position built from the seat's observation. Hidden
//! cards in it are drawn from the known decks, never read from a host.

use std::collections::{BTreeMap, BTreeSet};

use magic_table_proto::decision::{AttackPick, BlockPick};
use magic_table_proto::{
    ActionCode, ActionOption, AnswerSpec, AttackTargetRef, AttackerConstraint, AttackerSpec,
    BlockerSpec, CardRef, ChoiceId, DecisionPrompt, DecisionPurpose, KeywordInstance, ObjHandle,
    PermanentView, PhaseKind, PlayerView, PromptSpec, SeatId, SeatObservation, StepKind, TargetRef,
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

use super::knowledge::Knowledge;
use super::{BotMode, BotOptions};
use crate::cards::VizierCardIndex;
use crate::events::zone_for_location;
use crate::handles::{player_to_seat, seat_to_player, splitmix64};

/// The most cards of a library that a world holds. Deeper cards do not
/// matter within the search's depth.
const LIBRARY_CARDS: u32 = 18;

/// A target of a later step of the last plan.
#[derive(Clone, Debug)]
enum PlannedTargetHint {
    Player(SeatId),
    PermanentName(String),
}

/// The decision to search, from the seat's point of view.
#[derive(Clone, Copy)]
pub(super) struct Question<'a> {
    pub(super) observation: &'a SeatObservation,
    pub(super) prompt: &'a DecisionPrompt,
    pub(super) knowledge: &'a Knowledge,
    /// Seeds the worlds of this decision.
    pub(super) seed: u64,
    pub(super) deadline: Option<Deadline>,
}

struct HydratedWorld {
    position: HypotheticalPosition,
    wire_to_name: BTreeMap<ObjHandle, String>,
}

/// The search of one bot with what it keeps between decisions.
pub(super) struct BeliefSearch {
    pack: CardPack,
    card_index: VizierCardIndex,
    evaluator: MaterialEvaluator,
    memo: SearchMemo,
    planned_targets: Vec<PlannedTargetHint>,
}

impl BeliefSearch {
    pub(super) fn new(pack: CardPack) -> Self {
        Self {
            card_index: VizierCardIndex::from_pack(&pack),
            evaluator: MaterialEvaluator::new(pack.clone()),
            pack,
            memo: SearchMemo::default(),
            planned_targets: Vec::new(),
        }
    }

    pub(super) fn start_game(&mut self) {
        self.memo = SearchMemo::default();
        self.planned_targets.clear();
    }

    /// Clears any cached multi-step target plan (e.g., on cancellation/rejection).
    pub(super) fn clear_plan(&mut self) {
        self.planned_targets.clear();
    }

    /// Attempts to answer a follow-up `SelectTargets` prompt using a target
    /// selected by the preceding search decision's multi-step plan.
    pub(super) fn take_planned_targets(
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

    /// Searches the decision, or returns `None` for one that no world can
    /// stand for: more than two seats, a stack in progress, a card that the
    /// pack does not have, or a prompt that is no root of the search.
    pub(super) fn choose(
        &mut self,
        question: Question<'_>,
        options: &BotOptions,
        rejected: &BTreeSet<ChoiceId>,
    ) -> Option<AnswerSpec> {
        let Question {
            observation,
            prompt,
            seed,
            deadline,
            ..
        } = question;
        if observation.players.len() != 2 || !is_root(prompt, observation) {
            return None;
        }
        let worlds: Vec<HydratedWorld> = (0..options.worlds.clamp(1, 8) as u64)
            .filter_map(|world| self.hydrate_world(question, splitmix64(seed ^ world)))
            .collect();
        let first = worlds.first()?;
        let (reference, names) = (first.position.clone(), first.wire_to_name.clone());
        let positions: Vec<DecisionPosition> = worlds
            .into_iter()
            .map(|world| {
                DecisionPosition::new(world.position)
                    .with_step_horizon()
                    .with_quick_order()
                    .sharing_memo(self.memo.clone())
            })
            .collect();
        let limits = SearchLimits {
            max_depth: options.max_depth,
            max_nodes: options.max_nodes.max(16),
            max_rules_work: options.max_nodes.saturating_mul(600).max(20_000),
            work_per_transition: 2_000,
            actions_per_node: 48,
            table_entries: 4_096,
            deadline,
        };
        let me = seat_to_player(prompt.controller_seat);
        let report = match options.mode {
            BotMode::Mcts => belief_mcts_steps(&positions, &self.evaluator, me, limits, |at| {
                at.position().clone()
            }),
            BotMode::Minimax => belief_minimax(&positions, &self.evaluator, me, limits),
            BotMode::Heuristic => return None,
        }
        .ok()?;
        let chosen = report.action.or(report.static_action)?;
        self.decode_decision(&chosen, &reference, question, rejected, &names)
    }

    fn resolve_card(&self, card: Option<&CardRef>) -> Option<CardDefId> {
        self.card_index.resolve(&self.pack, card?)
    }

    /// A card for the places where the seat has no idea: a basic land, or
    /// any card of a known deck when the pack has no basic land.
    fn filler(&self, knowledge: &Knowledge) -> Option<CardDefId> {
        ["Plains", "Forest", "Mountain", "Island", "Swamp", "Wastes"]
            .into_iter()
            .find_map(|name| self.pack.id_for_name(name))
            .or_else(|| {
                knowledge
                    .deck_cards()
                    .find_map(|card| self.resolve_card(Some(card)))
            })
    }

    /// `count` cards for the places of `player` that the seat does not see.
    fn hidden_cards(
        &self,
        question: Question<'_>,
        player: &PlayerView,
        count: u32,
        seed: u64,
    ) -> Option<Vec<CardDefId>> {
        let count = count as usize;
        let filler = self.filler(question.knowledge)?;
        let mut cards: Vec<_> = question
            .knowledge
            .sample_hidden(player, question.observation, seed, count)
            .iter()
            .map(|card| self.resolve_card(Some(card)).unwrap_or(filler))
            .collect();
        cards.resize(count, filler);
        Some(cards)
    }

    fn hydrate_world(&self, question: Question<'_>, world_seed: u64) -> Option<HydratedWorld> {
        let obs = question.observation;
        let spec = &question.prompt.spec;
        let me = question.prompt.controller_seat;
        let p0_seat = obs.players[0].seat;
        let p1_seat = obs.players[1].seat;
        let p0_pid = seat_to_player(p0_seat);
        let p1_pid = seat_to_player(p1_seat);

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
            let library = pv.library_count.min(LIBRARY_CARDS);
            let unseen_hand = if pv.hand.is_some() { 0 } else { pv.hand_count };
            let mut unseen = self.hidden_cards(question, pv, unseen_hand + library, world_seed)?;
            let library = unseen.split_off(unseen_hand as usize);
            if let Some(hand) = &pv.hand {
                for zo in hand {
                    let def = self.resolve_card(zo.card.as_ref())?;
                    if let Some(name) = self.pack.name_for_definition(def) {
                        wire_to_name.insert(zo.handle, name.to_owned());
                    }
                    defs.push(def);
                }
            } else {
                defs.extend(&unseen);
                hidden_hands[idx] = unseen;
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
            // Put library remainder at bottom of deck (front of bottom-to-top vec).
            let mut combined = library;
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
        let boundary = map_turn_boundary(obs, spec);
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
            spec,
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

    fn decode_decision(
        &mut self,
        decision: &SimulationDecision,
        world: &HypotheticalPosition,
        question: Question<'_>,
        rejected: &BTreeSet<ChoiceId>,
        wire_to_name: &BTreeMap<ObjHandle, String>,
    ) -> Option<AnswerSpec> {
        let first = decision.steps.first()?;
        self.planned_targets = extract_planned_targets(&decision.steps[1..], world);

        match &question.prompt.spec {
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
                question.observation,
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

/// Whether the search can start at this prompt.
fn is_root(prompt: &DecisionPrompt, observation: &SeatObservation) -> bool {
    match &prompt.spec {
        PromptSpec::SelectAction { .. } => {
            prompt.purpose == DecisionPurpose::Priority && observation.stack.is_empty()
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
