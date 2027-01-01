#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! `VizierBot`: `magic-table/v1` Guest Bot for Vizier supporting both local
//! stdio NDJSON and remote WebSocket play across 2..=8 seats.

use std::collections::{BTreeMap, BTreeSet};

use magic_table_botkit::client::{
    BotHandler, ChooseContext, GameStartInfo, RejectedContext, first_legal_answer,
};
use magic_table_botkit::{CastPlanCache, DeckPosterior};
use magic_table_proto::decision::{AttackPick, BlockPick};
use magic_table_proto::{
    ActionCode, AnswerSpec, AttackTargetRef, BotCapabilities, BotTier, ChoiceId, DecisionAnswer,
    DecisionPurpose, KeywordInstance, ManaAnswer, ManaMode, ObjHandle, PermanentView, PhaseKind,
    PromptSpec, SeatId, SeatObservation, TargetRef,
};

use crate::shadow::{VizierBotMode, VizierSearchOptions, VizierShadowSearch};

/// Configuration for [`VizierBot`].
#[derive(Clone, Debug)]
pub struct VizierBotConfig {
    /// Display name announced during `hello`.
    pub name: String,
    /// Search options (`Mcts` default, `Minimax`, or `Heuristic`).
    pub search: VizierSearchOptions,
}

impl VizierBotConfig {
    /// Creates a default native belief-MCTS configuration.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            search: VizierSearchOptions::default(),
        }
    }
}

pub struct VizierBot {
    config: VizierBotConfig,
    shadow: Option<VizierShadowSearch>,
    plan_cache: CastPlanCache,
    posteriors: BTreeMap<SeatId, DeckPosterior>,
    rejected_choices: BTreeSet<ChoiceId>,
    spent_abilities: BTreeMap<(Option<ObjHandle>, Option<u32>), u8>,
    last_turn: u32,
    last_decision_seq: u64,
    last_cursor_seq: u64,
    last_priority_cursor_seq: u64,
    last_priority_choice: Option<ChoiceId>,
}

impl VizierBot {
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self::with_config(VizierBotConfig::new(name))
    }

    #[must_use]
    pub fn with_config(config: VizierBotConfig) -> Self {
        let shadow = if config.search.mode == VizierBotMode::Heuristic {
            None
        } else {
            match VizierShadowSearch::new(config.search.clone()) {
                Ok(s) => Some(s),
                Err(err) => {
                    eprintln!(
                        "vizier-table-bot: falling back to heuristic (failed to init card pack: {err})"
                    );
                    None
                }
            }
        };
        Self {
            config,
            shadow,
            plan_cache: CastPlanCache::new(),
            posteriors: BTreeMap::new(),
            rejected_choices: BTreeSet::new(),
            spent_abilities: BTreeMap::new(),
            last_turn: 0,
            last_decision_seq: 0,
            last_cursor_seq: 0,
            last_priority_cursor_seq: 0,
            last_priority_choice: None,
        }
    }

    fn choose_action(
        &self,
        obs: Option<&SeatObservation>,
        purpose: &DecisionPurpose,
        options: &[magic_table_proto::ActionOption],
        me: SeatId,
    ) -> Option<ChoiceId> {
        if *purpose == DecisionPurpose::MulliganKeepOrToss {
            let keep = options.iter().find(|o| {
                o.semantic.action == Some(ActionCode::Accept)
                    || o.semantic.boolean_value == Some(true)
            });
            let mull = options.iter().find(|o| {
                o.semantic.action == Some(ActionCode::Decline)
                    || o.semantic.boolean_value == Some(false)
            });
            if let (Some(o), Some(k), Some(m)) = (obs, keep, mull)
                && let Some(p) = o.players.iter().find(|p| p.seat == me)
                && let Some(hand) = &p.hand
            {
                let lands = hand
                    .iter()
                    .filter(|c| is_basic_land(c.card.as_ref()))
                    .count();
                let should_keep = hand.len() <= 5 || (2..=5).contains(&lands);
                return Some(if should_keep {
                    k.choice_id.clone()
                } else {
                    m.choice_id.clone()
                });
            }
            return keep
                .or_else(|| options.first())
                .map(|o| o.choice_id.clone());
        }

        let mut best: Option<(i32, ChoiceId)> = None;
        for opt in options {
            if self.rejected_choices.contains(&opt.choice_id)
                || self
                    .plan_cache
                    .is_blacklisted(self.last_cursor_seq, &opt.choice_id)
                || self.is_ability_exhausted(opt)
            {
                continue;
            }
            let score = match opt.semantic.action {
                Some(ActionCode::PlayLand) => 130,
                Some(ActionCode::CastSpell) => {
                    let is_main = obs.is_some_and(|o| {
                        o.active_seat == me
                            && matches!(
                                o.phase,
                                PhaseKind::PrecombatMain | PhaseKind::PostcombatMain
                            )
                    });
                    if is_main { 112 } else { 85 }
                }
                Some(ActionCode::ActivateAbility | ActionCode::KeywordBoardAction) => 62,
                Some(ActionCode::TakeSpecialAction) => 68,
                Some(ActionCode::Accept | ActionCode::PlayFirst | ActionCode::ApplyReplacement) => {
                    50
                }
                Some(ActionCode::PassPriority) => 0,
                Some(ActionCode::ActivateManaAbility) => -20,
                Some(ActionCode::Decline | ActionCode::DrawFirst) => -5,
                None => 5,
            };
            if best.as_ref().is_none_or(|(b, _)| score > *b) {
                best = Some((score, opt.choice_id.clone()));
            }
        }
        best.map(|(_, cid)| cid)
    }

    fn is_ability_exhausted(&self, opt: &magic_table_proto::ActionOption) -> bool {
        matches!(
            opt.semantic.action,
            Some(ActionCode::ActivateAbility | ActionCode::KeywordBoardAction)
        ) && self
            .spent_abilities
            .get(&(opt.semantic.source_handle, opt.semantic.ability_ordinal))
            .copied()
            .unwrap_or(0)
            >= 2
    }

    fn record_ability_use(&mut self, spec: &PromptSpec, cid: &ChoiceId) {
        if let PromptSpec::SelectAction { options } = spec
            && let Some(opt) = options.iter().find(|o| &o.choice_id == cid)
            && matches!(
                opt.semantic.action,
                Some(ActionCode::ActivateAbility | ActionCode::KeywordBoardAction)
            )
        {
            let count = self
                .spent_abilities
                .entry((opt.semantic.source_handle, opt.semantic.ability_ordinal))
                .or_insert(0);
            *count = count.saturating_add(1);
        }
    }

    fn choose_targets(
        obs: Option<&SeatObservation>,
        slots: &[magic_table_proto::TargetSlotSpec],
        me: SeatId,
    ) -> AnswerSpec {
        let mut out = Vec::with_capacity(slots.len());
        for slot in slots {
            let mut ranked: Vec<(i32, ChoiceId)> = slot
                .candidates
                .iter()
                .map(|c| {
                    let score = match c.target {
                        TargetRef::Player { seat } => {
                            if seat == me {
                                -100
                            } else {
                                let life = obs
                                    .and_then(|o| o.players.iter().find(|p| p.seat == seat))
                                    .map_or(20, |p| p.life);
                                118 - life
                            }
                        }
                        TargetRef::Object { handle } => obs.map_or(10, |o| {
                            if let Some(perm) = find_perm(o, handle) {
                                let p = perm.derived.power.unwrap_or(1);
                                let t = perm.derived.toughness.unwrap_or(1);
                                if perm.controller == me {
                                    -25
                                } else {
                                    96 + p * 12 + t * 2
                                }
                            } else {
                                5
                            }
                        }),
                    };
                    (score, c.choice_id.clone())
                })
                .collect();
            ranked.sort_by_key(|a| std::cmp::Reverse(a.0));
            let n = usize::try_from(slot.min.max(1).min(slot.max)).unwrap_or(1);
            out.push(magic_table_proto::TargetSlotPick {
                slot_id: slot.slot_id,
                picks: ranked.into_iter().take(n).map(|(_, cid)| cid).collect(),
            });
        }
        AnswerSpec::Targets { slots: out }
    }

    fn choose_attackers(
        obs: Option<&SeatObservation>,
        attackers: &[magic_table_proto::AttackerSpec],
        me: SeatId,
    ) -> AnswerSpec {
        let max_blk = obs.map_or(0, |o| max_opp_blocker_power(o, me));
        let mut picks = Vec::new();
        for spec in attackers {
            let Some(target) = spec
                .targets
                .iter()
                .min_by_key(|opt| match opt.target {
                    AttackTargetRef::Player { seat } => {
                        if seat == me {
                            i32::MAX
                        } else {
                            obs.and_then(|o| o.players.iter().find(|p| p.seat == seat))
                                .map_or(20, |p| p.life)
                        }
                    }
                    AttackTargetRef::Planeswalker { .. } => 100,
                    AttackTargetRef::Battle { .. } => 110,
                })
                .map(|o| o.target)
            else {
                continue;
            };
            if spec.must_attack {
                picks.push(AttackPick {
                    attacker: spec.attacker,
                    target,
                });
                continue;
            }
            let favorable = obs.is_none_or(|o| {
                find_perm(o, spec.attacker).is_some_and(|perm| {
                    let p = perm.derived.power.unwrap_or(0);
                    let t = perm.derived.toughness.unwrap_or(0);
                    p > 0
                        && (t > max_blk
                            || has_kw(perm, "flying")
                            || has_kw(perm, "vigilance")
                            || has_kw(perm, "deathtouch")
                            || has_kw(perm, "first_strike")
                            || p >= 3)
                })
            });
            if favorable {
                picks.push(AttackPick {
                    attacker: spec.attacker,
                    target,
                });
            }
        }
        AnswerSpec::Attackers {
            attacks: picks,
            bands: Vec::new(),
        }
    }

    fn choose_blockers(
        obs: Option<&SeatObservation>,
        blockers: &[magic_table_proto::BlockerSpec],
    ) -> AnswerSpec {
        let mut picks = Vec::new();
        for spec in blockers {
            if spec.valid_attackers.is_empty() {
                continue;
            }
            let Some(o) = obs else {
                if spec.must_block {
                    picks.push(BlockPick {
                        blocker: spec.blocker,
                        attackers: vec![spec.valid_attackers[0]],
                    });
                }
                continue;
            };
            let Some(blk) = find_perm(o, spec.blocker) else {
                continue;
            };
            let bp = blk.derived.power.unwrap_or(0);
            let bt = blk.derived.toughness.unwrap_or(0);
            let mut best: Option<(i32, ObjHandle)> = None;
            for &ah in &spec.valid_attackers {
                let Some(atk) = find_perm(o, ah) else {
                    continue;
                };
                if has_kw(atk, "menace") {
                    continue;
                }
                let ap = atk.derived.power.unwrap_or(0);
                let at = atk.derived.toughness.unwrap_or(0);
                let kills = bp >= at || has_kw(blk, "deathtouch");
                let survives = bt > ap && !has_kw(atk, "deathtouch");
                let score = if kills && survives {
                    200 + ap * 10
                } else if survives {
                    100 + ap * 6
                } else if kills && ap >= bp {
                    65 + ap * 5
                } else if spec.must_block || ap >= 4 {
                    25 + ap * 3
                } else {
                    -10
                };
                if score > 0 && best.as_ref().is_none_or(|(b, _)| score > *b) {
                    best = Some((score, ah));
                }
            }
            if let Some((_, ah)) = best {
                picks.push(BlockPick {
                    blocker: spec.blocker,
                    attackers: vec![ah],
                });
            }
        }
        AnswerSpec::Blockers { blocks: picks }
    }
}

impl BotHandler for VizierBot {
    fn capabilities(&self) -> BotCapabilities {
        let tier = if self.shadow.is_some() {
            BotTier::Tier1SnapshotSearch
        } else {
            BotTier::Tier0RedactedPolicy
        };
        BotCapabilities {
            bot_name: self.config.name.clone(),
            engine_family: "vizier".to_owned(),
            bot_tier: tier,
            requires_open_decklist: false,
            max_seats: 8,
            preferred_mana_mode: ManaMode::EngineAutopay,
        }
    }

    fn on_game_start(&mut self, info: &GameStartInfo) {
        self.plan_cache.clear_plan();
        self.rejected_choices.clear();
        self.spent_abilities.clear();
        self.last_turn = 0;
        self.last_decision_seq = 0;
        self.last_cursor_seq = 0;
        self.last_priority_cursor_seq = 0;
        self.last_priority_choice = None;
        self.posteriors.clear();
        for (&seat, disclosed) in &info.other_decks {
            self.posteriors
                .insert(seat, DeckPosterior::from_disclosed(seat, disclosed, None));
        }
        if let Some(shadow) = &mut self.shadow {
            shadow.on_game_start(info);
        }
    }

    fn choose(&mut self, ctx: &ChooseContext<'_>) -> DecisionAnswer {
        if ctx.prompt.decision_seq != self.last_decision_seq {
            self.rejected_choices.clear();
            self.last_decision_seq = ctx.prompt.decision_seq;
        }
        if ctx.cursor.seq != self.last_cursor_seq {
            self.last_cursor_seq = ctx.cursor.seq;
            self.plan_cache.prune_blacklist_before(ctx.cursor.seq);
        }
        if let Some(o) = ctx.observation
            && o.turn != self.last_turn
        {
            self.last_turn = o.turn;
            self.spent_abilities.clear();
        }
        if ctx.prompt.cancel_only && ctx.prompt.can_cancel {
            if let Some(cid) = self.last_priority_choice.clone() {
                self.plan_cache
                    .blacklist_choice(self.last_priority_cursor_seq, cid);
            }
            if let Some(shadow) = &mut self.shadow {
                shadow.clear_plan();
            }
            return DecisionAnswer::Cancel {
                interaction_id: ctx.prompt.interaction_id.clone(),
            };
        }

        let mut blocked = self.rejected_choices.clone();
        if let Some(set) = self.plan_cache.blacklisted_for_seq(ctx.cursor.seq) {
            blocked.extend(set.iter().cloned());
        }
        if let PromptSpec::SelectAction { options } = &ctx.prompt.spec {
            for opt in options {
                if self.is_ability_exhausted(opt) {
                    blocked.insert(opt.choice_id.clone());
                }
            }
        }

        // 1. Reuse planned targets from the preceding search decision when applicable.
        if let PromptSpec::SelectTargets { slots, .. } = &ctx.prompt.spec
            && let Some(shadow) = &mut self.shadow
            && let Some(payload) = shadow.take_planned_targets(ctx.observation, slots)
        {
            return DecisionAnswer::Submit {
                interaction_id: ctx.prompt.interaction_id.clone(),
                payload,
            };
        }

        // 2. Try native Vizier belief search (MCTS / Minimax over redacted worlds).
        if let Some(shadow) = &mut self.shadow
            && let Some(payload) = shadow.choose(ctx, &self.posteriors, &blocked)
        {
            if ctx.prompt.purpose == DecisionPurpose::Priority
                && let AnswerSpec::Choose { ref choice_id } = payload
            {
                self.last_priority_cursor_seq = ctx.cursor.seq;
                self.last_priority_choice = Some(choice_id.clone());
                self.record_ability_use(&ctx.prompt.spec, choice_id);
            }
            return DecisionAnswer::Submit {
                interaction_id: ctx.prompt.interaction_id.clone(),
                payload,
            };
        }

        let me = ctx.prompt.controller_seat;
        let obs = ctx.observation;
        let payload = match &ctx.prompt.spec {
            PromptSpec::SelectAction { options } => {
                if let Some(cid) = self.choose_action(obs, &ctx.prompt.purpose, options, me) {
                    if ctx.prompt.purpose == DecisionPurpose::Priority {
                        self.last_priority_cursor_seq = ctx.cursor.seq;
                        self.last_priority_choice = Some(cid.clone());
                        self.record_ability_use(&ctx.prompt.spec, &cid);
                    }
                    AnswerSpec::Choose { choice_id: cid }
                } else {
                    return first_legal_answer(ctx.prompt, &blocked);
                }
            }
            PromptSpec::SelectTargets { slots, .. } => Self::choose_targets(obs, slots, me),
            PromptSpec::DeclareAttackers {
                attackers,
                allow_bands: _,
            } => Self::choose_attackers(obs, attackers, me),
            PromptSpec::DeclareBlockers { blockers, .. } => Self::choose_blockers(obs, blockers),
            PromptSpec::PayMana {
                can_confirm_auto, ..
            } => {
                if *can_confirm_auto {
                    AnswerSpec::Mana(ManaAnswer::ConfirmAuto)
                } else if ctx.prompt.can_cancel {
                    if let Some(cid) = self.last_priority_choice.clone() {
                        self.plan_cache
                            .blacklist_choice(self.last_priority_cursor_seq, cid);
                    }
                    if let Some(shadow) = &mut self.shadow {
                        shadow.clear_plan();
                    }
                    return DecisionAnswer::Cancel {
                        interaction_id: ctx.prompt.interaction_id.clone(),
                    };
                } else {
                    return first_legal_answer(ctx.prompt, &blocked);
                }
            }
            PromptSpec::SelectModes { .. }
            | PromptSpec::ChooseNumber { .. }
            | PromptSpec::AssignAmounts { .. }
            | PromptSpec::SelectObjects { .. }
            | PromptSpec::ArrangeCards { .. }
            | PromptSpec::OrderObjects { .. }
            | PromptSpec::AssignCombatDamage { .. }
            | PromptSpec::ChooseValue { .. }
            | PromptSpec::MatchControl { .. } => {
                return first_legal_answer(ctx.prompt, &self.rejected_choices);
            }
        };

        DecisionAnswer::Submit {
            interaction_id: ctx.prompt.interaction_id.clone(),
            payload,
        }
    }

    fn on_action_rejected(&mut self, ctx: &RejectedContext<'_>) -> DecisionAnswer {
        if let Some(shadow) = &mut self.shadow {
            shadow.clear_plan();
        }
        if ctx.prompt.can_cancel {
            if let Some(cid) = self.last_priority_choice.clone() {
                self.plan_cache
                    .blacklist_choice(self.last_priority_cursor_seq, cid);
            }
            return DecisionAnswer::Cancel {
                interaction_id: ctx.prompt.interaction_id.clone(),
            };
        }
        if matches!(ctx.prompt.spec, PromptSpec::DeclareAttackers { .. }) {
            return DecisionAnswer::Submit {
                interaction_id: ctx.prompt.interaction_id.clone(),
                payload: AnswerSpec::Attackers {
                    attacks: Vec::new(),
                    bands: Vec::new(),
                },
            };
        }
        if matches!(ctx.prompt.spec, PromptSpec::DeclareBlockers { .. }) {
            return DecisionAnswer::Submit {
                interaction_id: ctx.prompt.interaction_id.clone(),
                payload: AnswerSpec::Blockers { blocks: Vec::new() },
            };
        }
        first_legal_answer(ctx.prompt, &self.rejected_choices)
    }
}

fn find_perm(obs: &SeatObservation, handle: ObjHandle) -> Option<&PermanentView> {
    obs.players
        .iter()
        .flat_map(|p| p.battlefield.iter())
        .find(|perm| perm.handle == handle)
}

fn has_kw(perm: &PermanentView, kw: &str) -> bool {
    perm.derived.keywords.iter().any(|k| match k {
        KeywordInstance::Simple { name }
        | KeywordInstance::WithCost { name, .. }
        | KeywordInstance::WithQuality { name, .. }
        | KeywordInstance::WithAmount { name, .. } => name == kw,
    })
}

fn max_opp_blocker_power(obs: &SeatObservation, me: SeatId) -> i32 {
    obs.players
        .iter()
        .filter(|p| p.seat != me)
        .flat_map(|p| p.battlefield.iter())
        .filter(|perm| !perm.tapped && perm.derived.types.iter().any(|t| t == "Creature"))
        .map(|perm| perm.derived.power.unwrap_or(0))
        .max()
        .unwrap_or(0)
}

fn is_basic_land(card: Option<&magic_table_proto::CardRef>) -> bool {
    card.is_some_and(|c| {
        matches!(
            c.face_name.as_str(),
            "Plains" | "Island" | "Swamp" | "Mountain" | "Forest" | "Wastes"
        )
    })
}
