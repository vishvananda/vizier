#[path = "combat_attack_observation.rs"]
mod attack_observation;

#[path = "combat_assignment_phase.rs"]
mod assignment_phase;
#[path = "combat_damage_defaults.rs"]
mod damage_defaults;

use std::collections::{BTreeMap, BTreeSet};

use vizier_core::{CheckedI64, ObjectId, PlayerId, StateRevision};
use vizier_rules::{CombatCharge, CombatCostUnit};

use super::combat_blocker_count::AttackIndex;
use super::combat_companion::Declared;
use super::command::{BoundaryPlan, faulted, rejected};
use super::{
    AttackBand, BlockAssignment, CombatDamageChoice, CombatDamageTarget, CommandRejection,
    EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
};
use crate::state::{
    AttackOrigin, AttackerAssignment, BLOCKED_SINCE_UPKEEP_DESIGNATION,
    BLOCKED_THIS_TURN_DESIGNATION, BandId, BlockOrigin, BlockStatus, BlockerAssignment,
    CombatDamageAssignment, CombatDamageRecipient, CombatStage, CombatState, DamageDivision,
    DamageEvent, DamageRecipient, DamageSourceAssignment, DamageStepKind, DamageStepState,
    DefenderRef, DesignationOccurrenceId, DesignationState, Duration, MagicEventKind,
    ObjectReference, ObjectRole, PhaseKind, PriorityState, RuleTag, RulesSource, StepKind,
    TurnIdRef, TypedValue,
};

#[path = "combat_resolution.rs"]
mod resolution;

use resolution::combat_participants;

#[derive(Debug, Clone, PartialEq, Eq)]
enum CombatAssignmentError {
    Rejected(CommandRejection),
    Faulted(EngineFault),
}

struct DeclaredBlockGroup {
    blocker: ObjectId,
    controller: PlayerId,
    attackers: Vec<ObjectId>,
    selections: usize,
}

impl CombatAssignmentError {
    fn into_fault(self) -> EngineFault {
        match self {
            Self::Rejected(_) => EngineFault::CombatDamageStep,
            Self::Faulted(error) => error,
        }
    }
}

/// The source of the changes that a declaration of attackers makes.
pub(super) const DECLARATION: RuleTag = RuleTag(30);

impl MagicEngine {
    pub(super) fn declare_attackers(
        &mut self,
        meta: MagicCommandMeta,
        attackers: &[ObjectId],
        defender: PlayerId,
        bands: &[AttackBand],
        attacker_defenders: &[super::AttackerDefender],
    ) -> MagicOutcome {
        if self.active_player() != Some(meta.player)
            || !matches!(self.active_flow().priority, PriorityState::Unavailable)
            || self.active_flow().turn.phase != PhaseKind::Combat
            || self.active_flow().turn.step != Some(StepKind::DeclareAttackers)
        {
            return rejected(CommandRejection::AttackDeclarationUnavailable);
        }
        let Some(before_combat) = self.active_flow().combat.clone() else {
            return faulted(EngineFault::CombatMissing);
        };
        if before_combat.stage != CombatStage::Beginning
            || !before_combat.defending_players.contains(&defender)
        {
            return rejected(CommandRejection::IllegalDefender);
        }
        let plan = match super::attack_defenders::plan(
            self,
            meta.player,
            attackers,
            defender,
            attacker_defenders,
            bands,
        ) {
            Ok(plan) => plan,
            Err(error) => return rejected(error),
        };
        let declarations = attackers
            .iter()
            .map(|&attacker| {
                super::attack_defenders::defending_player(
                    self,
                    meta.player,
                    &plan.defenders[&attacker],
                )
                .map(|defending_player| (attacker, defending_player))
                .ok_or(CommandRejection::IllegalDefender)
            })
            .collect::<Result<Vec<_>, _>>();
        let declarations = match declarations {
            Ok(declarations) => declarations,
            Err(error) => return rejected(error),
        };
        if vizier_engine::combat::validate_declarations(&declarations, |attacker, _defender| {
            self.can_attack_target(attacker, meta.player, &plan.defenders[&attacker])
        })
        .is_err()
        {
            return rejected(CommandRejection::IllegalAttacker);
        }
        let vanilla_combat =
            !crate::state::verifying_memos() && self.rules_query().has_vanilla_combat_battlefield();
        if !vanilla_combat
            && (self.pack.has_attack_requirements() || !self.state.effects().is_empty())
            && !super::attack_requirement::AttackConditions::read(self, meta.player)
                .is_some_and(|conditions| conditions.admits(self, &plan.defenders))
        {
            return rejected(CommandRejection::IllegalAttacker);
        }
        if !vanilla_combat
            && (self.pack.has_exert() || self.in_flight.is_some())
            && let Some(outcome) = super::exert_attack::begin(self, meta, attackers)
        {
            return outcome;
        }
        if !vanilla_combat
            && (self.pack.has_enlist() || self.in_flight.is_some())
            && let Some(outcome) = super::enlist_attack::begin(self, meta, attackers)
        {
            return outcome;
        }
        if !vanilla_combat
            && let Some(outcome) =
                super::combat_attack_payment::begin(self, meta, attackers, defender, bands, &plan)
        {
            return outcome;
        }
        self.commit_declared_attackers(meta, attackers, defender, &plan, Vec::new(), None)
    }

    /// What each blocking creature costs its controller.
    fn blocker_costs(&self, blocks: &[BlockAssignment]) -> Vec<(ObjectId, CombatCharge)> {
        let Some(combat) = self.active_flow().combat.as_ref() else {
            return Vec::new();
        };
        if blocks.is_empty() {
            return Vec::new();
        }
        let attacks = AttackIndex::new(combat);
        let mut blocked = BTreeMap::<ObjectId, Vec<ObjectId>>::new();
        for block in blocks {
            let members = attacks
                .get(block.attacker)
                .map_or(&[][..], |(_, band)| band);
            blocked
                .entry(block.blocker)
                .or_default()
                .extend_from_slice(members);
        }
        blocked
            .into_iter()
            .filter_map(|(blocker, attackers)| {
                let cost = self.paid_block_cost(blocker, &attackers);
                (!cost.is_nothing()).then_some((blocker, cost))
            })
            .collect()
    }

    /// Whether this block carries no cost, so that a requirement can force
    /// it (rule 509.1c). A tax of zero is a cost that nothing has to pay.
    pub(super) fn block_is_free(&self, blocker: ObjectId, attackers: &[ObjectId]) -> bool {
        super::live_rules::tax(self, blocker, |kind, _| {
            kind == vizier_rules::CombatTax::Block
        })
        .is_none()
            && self.paid_block_cost(blocker, attackers).is_nothing()
    }

    pub(super) fn block_cost(&self, blocks: &[BlockAssignment]) -> CombatCharge {
        self.blocker_costs(blocks)
            .into_iter()
            .map(|(_, cost)| cost)
            .fold(CombatCharge::default(), CombatCharge::and)
    }

    /// The player who pays for the assigned blockers can differ from the
    /// player declaring them. One payment cursor has one payer.
    pub(super) fn block_cost_payer(&self, blocks: &[BlockAssignment]) -> Option<PlayerId> {
        let costs = self.blocker_costs(blocks);
        let (first, _) = costs.first()?;
        let payer = self.controller(*first)?;
        costs
            .iter()
            .all(|(blocker, _)| self.controller(*blocker) == Some(payer))
            .then_some(payer)
    }

    fn declared_attackers_combat(
        &self,
        player: PlayerId,
        before_combat: &vizier_core::Shared<CombatState>,
        attackers: &[ObjectId],
        defender: PlayerId,
        plan: &super::attack_defenders::AttackPlan,
    ) -> vizier_core::Shared<CombatState> {
        let mut after_combat = before_combat.clone();
        let after_mut = after_combat.make_mut();
        after_mut.stage = CombatStage::AttackersDeclared;
        after_mut.had_attackers |= !attackers.is_empty();
        after_mut.defending_players = plan
            .defenders
            .values()
            .filter_map(|target| super::attack_defenders::defending_player(self, player, target))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if after_mut.defending_players.is_empty() {
            after_mut.defending_players.push(defender);
        }
        after_mut.attackers = attackers
            .iter()
            .map(|attacker| AttackerAssignment {
                attacker: *attacker,
                controller: player,
                origin: AttackOrigin::Declared,
                declared_defender: plan.defenders[attacker].clone(),
                current_defender: Some(plan.defenders[attacker].clone()),
                defending_player: super::attack_defenders::defending_player(
                    self,
                    player,
                    &plan.defenders[attacker],
                )
                .expect("validated defender"),
                declared_at: self.state.next_event,
                block_status: BlockStatus::Unblocked,
                band: plan.bands.get(attacker).copied(),
                blockers_seen: BTreeSet::new(),
            })
            .collect();
        after_mut
            .player_attacks
            .extend(after_mut.attackers.iter().filter_map(|assignment| {
                match assignment.declared_defender {
                    crate::state::DefenderRef::Player(player) => {
                        Some((assignment.controller, player))
                    }
                    crate::state::DefenderRef::Planeswalker(_)
                    | crate::state::DefenderRef::Battle(_) => None,
                }
            }));
        after_combat
    }

    pub(super) fn commit_declared_attackers(
        &mut self,
        meta: MagicCommandMeta,
        attackers: &[ObjectId],
        defender: PlayerId,
        plan: &super::attack_defenders::AttackPlan,
        sacrifices: Vec<ObjectId>,
        payment: Option<super::combat_declaration_payment::DeclarationPayment>,
    ) -> MagicOutcome {
        let Some(before_combat) = self.active_flow().combat.clone() else {
            return faulted(EngineFault::CombatMissing);
        };
        let after_combat =
            self.declared_attackers_combat(meta.player, &before_combat, attackers, defender, plan);
        let mut mutations = vec![MagicEventKind::CombatChanged {
            game: self.state.active_game_id(),
            flow: self.active_flow_id(),
            before: Some(before_combat),
            after: Some(after_combat.clone()),
        }];
        let eligibility = super::attack_eligibility::record(self, meta.player, attackers);
        match eligibility {
            Ok(eligibility) => mutations.extend(eligibility),
            Err(error) => return faulted(error),
        }
        mutations.extend(super::combat_casting_restriction::record(
            self,
            &after_combat,
        ));
        if let Err(error) = super::player_relations::record(
            self,
            meta.player,
            &after_combat,
            attackers,
            &mut mutations,
        ) {
            return faulted(error);
        }
        if !self.state.effects().is_empty()
            && let Err(error) = super::schedule::registered_turn::record_attackers(
                self.rules_query(),
                meta.player,
                attackers,
                &mut mutations,
            )
        {
            return faulted(error);
        }
        let vanilla_combat =
            !crate::state::verifying_memos() && self.rules_query().has_vanilla_combat_battlefield();
        for attacker in attackers {
            let ObjectRole::Permanent(before) = self
                .state
                .objects()
                .get(*attacker)
                .expect("validated attacker")
                .role
                .clone()
            else {
                unreachable!("validated attacker role")
            };
            let mut after = before.clone();
            if vanilla_combat || !self.object_has_keyword(*attacker, "Vigilance") {
                after.set_tapped(true, self.state.next_timestamp);
            }
            after.last_declared_attacker_turn = Some(self.active_flow().turn.turn);
            let tapped_by = (!before.tapped && after.tapped).then_some(meta.player);
            mutations.push(MagicEventKind::PermanentChanged {
                object: *attacker,
                before,
                after,
                tapped_by,
            });
        }
        let before_usage = self.player(meta.player).expect("player").turn_usage.clone();
        let mut after_usage = before_usage.clone();
        if after_usage
            .record(
                crate::state::TurnUsageKind::AttackDeclaration,
                i64::from(!attackers.is_empty()).into(),
            )
            .is_err()
        {
            return faulted(EngineFault::AttackCountOverflow);
        }
        mutations.push(MagicEventKind::TurnUsageChanged {
            game: self.state.active_game_id(),
            player: meta.player,
            before: before_usage,
            after: after_usage,
        });
        let mut declaration_triggers = Vec::new();
        if !vanilla_combat
            && (self.pack.has_exert() || self.in_flight.is_some())
            && let Err(error) = super::exert_attack::append(
                self,
                meta.player,
                defender,
                &mut mutations,
                &mut declaration_triggers,
            )
        {
            return faulted(error);
        }
        if !vanilla_combat
            && (self.pack.has_enlist() || self.in_flight.is_some())
            && let Err(error) = super::enlist_attack::append(
                self,
                attackers,
                &mut mutations,
                &mut declaration_triggers,
            )
        {
            return faulted(error);
        }
        let has_cost = !sacrifices.is_empty() || payment.is_some();
        let settled_combat = !has_cost && self.settled_isolated_combat_ready();
        let requests = match sacrifices
            .into_iter()
            .map(|object| super::forced_sacrifice::sacrifice_request(self, object))
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        let payment =
            payment.unwrap_or_else(super::combat_declaration_payment::DeclarationPayment::free);
        let mut boundary = BoundaryPlan {
            before: payment.before,
            before_zone_change_batches: payment.zone_change_batches,
            middle: mutations,
            middle_zone_change_batches: if requests.is_empty() {
                Vec::new()
            } else {
                vec![requests]
            },
            mana_activations: payment.mana_activations,
            ..BoundaryPlan::default()
        };
        let mut observed = if settled_combat {
            Vec::new()
        } else {
            match attack_observation::observe(self, meta, attackers, defender, &boundary) {
                Ok(value) => value,
                Err(error) => return faulted(error),
            }
        };
        if !settled_combat && !self.state.effects().is_empty() && !observed.is_empty() {
            match super::created_watchers::next_attacks(self.rules_query(), &observed) {
                Ok(removals) => boundary.middle.extend(removals),
                Err(error) => return faulted(error),
            }
        }
        // Exert and enlist triggers are not caused by an attack.
        if !declaration_triggers.is_empty()
            && self.pack.has_trigger_rules()
            && let Err(error) = super::trigger_rule::apply_uncaused(
                self.rules_query(),
                &mut declaration_triggers,
                0,
            )
        {
            return faulted(error);
        }
        observed.extend(declaration_triggers);
        if !observed.is_empty() {
            if let Err(error) = super::trigger_once_each_turn::append_queued_marks(
                &self.state,
                self.query_environment(),
                &mut observed,
                &mut boundary.middle,
            ) {
                return faulted(error);
            }
            let trigger_mutations = match super::triggers::enqueue_triggers(&self.state, observed) {
                Ok(value) => value,
                Err(error) => return faulted(error),
            };
            boundary.middle.extend(trigger_mutations);
        }
        self.in_flight = None;
        boundary.middle.push(self.combat_priority(meta.player));
        if settled_combat {
            return self.commit_settled_combat_events(
                meta,
                &RulesSource::Rule(DECLARATION),
                boundary.middle,
            );
        }
        if !has_cost {
            return self.commit(meta, RulesSource::Rule(DECLARATION), boundary.middle);
        }
        self.commit_with_state_based_plan(
            meta,
            RulesSource::Rule(DECLARATION),
            boundary,
            meta.player,
        )
    }

    pub(super) fn declare_blockers(
        &mut self,
        meta: MagicCommandMeta,
        blocks: &[BlockAssignment],
    ) -> MagicOutcome {
        self.declare_blockers_paid(meta, blocks, None)
    }

    /// Declares `blocks`, with what their payment did when they cost mana
    /// and were paid for; one that costs mana and was not asks for it.
    pub(super) fn declare_blockers_paid(
        &mut self,
        meta: MagicCommandMeta,
        blocks: &[BlockAssignment],
        payment: Option<super::combat_declaration_payment::DeclarationPayment>,
    ) -> MagicOutcome {
        if !matches!(self.active_flow().priority, PriorityState::Unavailable)
            || self.active_flow().turn.step != Some(StepKind::DeclareBlockers)
        {
            return rejected(CommandRejection::BlockDeclarationUnavailable);
        }
        let Some(before) = self.active_flow().combat.clone() else {
            return faulted(EngineFault::CombatMissing);
        };
        // The defending players whose blocks this player declares now.
        let covered = self.blocks_declarable_by(&before, meta.player);
        if before.stage != CombatStage::AttackersDeclared || covered.is_empty() {
            return rejected(CommandRejection::NotDefendingPlayer);
        }
        let attacks = AttackIndex::new(&before);
        let mut pairs = smallvec::SmallVec::<[(ObjectId, ObjectId); 16]>::new();
        let mut blocker_groups = Vec::<DeclaredBlockGroup>::with_capacity(blocks.len());
        for block in blocks {
            let Some((defender, band)) = attacks.get(block.attacker) else {
                return rejected(CommandRejection::IllegalBlocker);
            };
            // Nobody declares for another defending player.
            if !covered.contains(&defender)
                || !self.can_block(block.blocker, defender)
                || !self.can_block_attacker(block.blocker, block.attacker)
            {
                return rejected(CommandRejection::IllegalBlocker);
            }
            let index = if let Some(index) = blocker_groups
                .iter()
                .position(|group| group.blocker == block.blocker)
            {
                index
            } else {
                let index = blocker_groups.len();
                blocker_groups.push(DeclaredBlockGroup {
                    blocker: block.blocker,
                    controller: defender,
                    attackers: Vec::with_capacity(band.len()),
                    selections: 0,
                });
                index
            };
            let group = &mut blocker_groups[index];
            if group.controller != defender {
                return rejected(CommandRejection::IllegalBlocker);
            }
            if group.selections >= self.block_capacity(block.blocker) {
                return rejected(CommandRejection::IllegalBlocker);
            }
            for &attacker in band {
                let pair = (block.blocker, attacker);
                if pairs.contains(&pair) {
                    return rejected(CommandRejection::IllegalBlocker);
                }
                pairs.push(pair);
            }
            group.selections += 1;
            group.attackers.extend_from_slice(band);
        }
        let mut after = before.clone();
        after.stage = CombatStage::BlockersDeclared;
        after.declared_defenders.clear();
        // The blocks of the players that declared earlier stand before
        // these.
        let earlier = after.blockers.len();
        after
            .blockers
            .extend(blocker_groups.into_iter().map(|block| BlockerAssignment {
                blocker: block.blocker,
                controller: block.controller,
                attackers: block.attackers,
                origin: BlockOrigin::Declared,
                declared_at: self.state.next_event,
            }));
        let declaring = |player: &PlayerId| covered.contains(player);
        let vanilla_combat =
            !crate::state::verifying_memos() && self.rules_query().has_vanilla_combat_battlefield();
        let has_effects = !self.state.effects().is_empty();
        if !vanilla_combat
            && (self.pack.has_forced_blocking() || has_effects)
            && !super::attack_cap::Caps::read(self).is_some_and(|caps| {
                caps.blockers
                    .is_none_or(|limit| after.blockers.len() <= limit)
            })
        {
            return rejected(CommandRejection::IllegalBlocker);
        }
        if !vanilla_combat
            && (self.pack.has_blocker_count_rules() || has_effects)
            && !super::combat_blocker_count::declaration_allowed(self, &after)
        {
            return rejected(CommandRejection::IllegalBlocker);
        }
        if !vanilla_combat
            && (self.pack.has_forced_blocking() || has_effects)
            && before
                .defending_players
                .iter()
                .filter(|player| declaring(player))
                .any(|player| {
                    !super::forced_blocking::requirements_satisfied(self, *player, &after)
                })
        {
            return rejected(CommandRejection::IllegalBlocker);
        }
        if !vanilla_combat
            && (self.pack.has_forced_blocking() || has_effects)
            && after.blockers.iter().any(|blocker| {
                let needs = super::combat_companion::needs(self, blocker.blocker, Declared::Block);
                !super::combat_companion::met(
                    &needs,
                    after
                        .blockers
                        .iter()
                        .map(|other| &other.blocker)
                        .filter(|other| **other != blocker.blocker),
                )
            })
        {
            return rejected(CommandRejection::IllegalBlocker);
        }
        let mut payment = payment;
        let charge = if vanilla_combat {
            CombatCharge::default()
        } else {
            after.blockers[earlier..]
                .iter()
                .map(|block| self.paid_block_cost(block.blocker, &block.attackers))
                .fold(CombatCharge::default(), CombatCharge::and)
        };
        if !charge.is_nothing() {
            let Some(payer) = self.block_cost_payer(blocks) else {
                return rejected(CommandRejection::IllegalPaymentDecision);
            };
            if !super::life_paid_mana::can_pay_life(&*self, payer, charge.life.into()) {
                return rejected(CommandRejection::CannotPay);
            }
            if payment.is_none()
                && charge.generic > 0
                && !super::combat_declaration_payment::is_free(self, payer, charge.generic)
            {
                return super::combat_declaration_payment::suspend(
                    self,
                    meta,
                    None,
                    Some(super::MagicCommand::DeclareBlockers {
                        blocks: blocks.to_vec(),
                    }),
                );
            }
            payment = match super::combat_declaration_payment::with_life(
                self,
                payer,
                charge.life,
                payment,
            ) {
                Ok(payment) => payment,
                Err(rejection) => return rejected(rejection),
            };
        }
        let source = RulesSource::Rule(RuleTag(31));
        let waiting = before.defending_players.iter().any(|player| {
            !declaring(player)
                && !before.declared_defenders.contains(player)
                && self.can_block_any(&before, *player)
        });
        let declared_by = if waiting { covered.clone() } else { Vec::new() };
        let Some(payment) = payment else {
            let settled_combat = self.settled_isolated_combat_ready();
            return match self.block_declaration_mutations(after.into_inner().blockers, &declared_by)
            {
                Ok(mutations) if settled_combat => {
                    self.commit_settled_combat_events(meta, &source, mutations)
                }
                Ok(mutations) => self.commit(meta, source, mutations),
                Err(error) => faulted(error),
            };
        };
        let mut boundary = BoundaryPlan {
            before: payment.before,
            before_zone_change_batches: payment.zone_change_batches,
            mana_activations: payment.mana_activations,
            ..BoundaryPlan::default()
        };
        let staged = match self.preview_boundary_prefix(meta, source.clone(), boundary.clone()) {
            Ok(state) => state,
            Err(error) => return faulted(error),
        };
        match self.query_staged_state(staged, |engine| {
            engine.block_declaration_mutations(after.into_inner().blockers, &declared_by)
        }) {
            Ok(mutations) => boundary.middle = mutations,
            Err(error) => return faulted(error),
        }
        self.commit_plan(meta, source, boundary)
    }

    /// Rules 509.1 and 802.4: the defending players declare blockers in APNAP
    /// order. This is the next one that has a block to declare. A player that
    /// has none declares nothing without being asked. The work is one walk of
    /// the creatures and the attackers for each defending player.
    pub(super) fn blocker_due(&self, combat: &CombatState) -> Option<PlayerId> {
        self.players_in_apnap_order().into_iter().find(|player| {
            combat.defending_players.contains(player)
                && !combat.declared_defenders.contains(player)
                && self.can_block_any(combat, *player)
        })
    }

    /// The defending player whose declaration comes next: the one that has a
    /// block to declare, or when nobody can block, the lowest-numbered one
    /// that is in the game and has not declared (rule 800.4a). No order
    /// shows between declarations of nothing.
    pub(super) fn next_block_declaration(&self, combat: &CombatState) -> Option<PlayerId> {
        if let [only] = combat.defending_players.as_slice() {
            return (!combat.declared_defenders.contains(only)
                && self.rules_query().player_is_playing(*only))
            .then_some(*only);
        }
        self.blocker_due(combat).or_else(|| {
            combat
                .defending_players
                .iter()
                .copied()
                .filter(|player| {
                    self.rules_query().player_is_playing(*player)
                        && !combat.declared_defenders.contains(player)
                })
                .min()
        })
    }

    /// The defending players whose blocks `player` can declare now: their own,
    /// or those that an effect gave to `player`, when the next declaration is
    /// one that `player` makes, and else none (rules 509.1 and 802.4). The
    /// native game and each player's view read this one rule. The work is one
    /// walk of the defending players beside the next declaration.
    pub(super) fn blocks_declarable_by(
        &self,
        combat: &CombatState,
        player: PlayerId,
    ) -> Vec<PlayerId> {
        let declarer = |defender| super::rule_query_effect::block_declarer(self, defender);
        if self.next_block_declaration(combat).map(declarer) != Some(player) {
            return Vec::new();
        }
        combat
            .defending_players
            .iter()
            .copied()
            .filter(|defender| {
                !combat.declared_defenders.contains(defender)
                    && self.rules_query().player_is_playing(*defender)
                    && declarer(*defender) == player
            })
            .collect()
    }

    /// Whether the player has a creature that could block a creature which
    /// attacks that player or one of its permanents.
    fn can_block_any(&self, combat: &CombatState, player: PlayerId) -> bool {
        let attackers = combat
            .attackers
            .iter()
            .filter(|attack| attack.defending_player == player)
            .map(|attack| attack.attacker)
            .collect::<Vec<_>>();
        !attackers.is_empty()
            && self.creatures().into_iter().any(|object| {
                self.can_block(object, player)
                    && attackers
                        .iter()
                        .any(|attacker| self.can_block_attacker(object, *attacker))
            })
    }

    /// Whether a declaration of blockers can still come once `leaving` is
    /// out of the game: a defending player in the game has not made one
    /// (rules 509.1 and 800.4a). One pass of the defending players.
    pub(super) fn blocks_awaited(&self, combat: &CombatState, leaving: Option<PlayerId>) -> bool {
        combat.defending_players.iter().any(|player| {
            Some(*player) != leaving
                && self.rules_query().player_is_playing(*player)
                && !combat.declared_defenders.contains(player)
        })
    }

    /// Commit `before`, then end a declaration of blockers that no player is
    /// left to make, with the blocks that stand (rule 800.4a).
    pub(super) fn end_block_declaration(
        &mut self,
        meta: MagicCommandMeta,
        source: RulesSource,
        before: Vec<MagicEventKind>,
    ) -> MagicOutcome {
        let mut boundary = BoundaryPlan {
            before,
            ..BoundaryPlan::default()
        };
        let staged = match self.preview_boundary_prefix(meta, source.clone(), boundary.clone()) {
            Ok(state) => state,
            Err(error) => return faulted(error),
        };
        match self.query_staged_state(staged, |engine| {
            let combat = engine.active_flow().combat.as_ref();
            let blockers = combat.map(|combat| combat.blockers.clone());
            engine.block_declaration_mutations(blockers.unwrap_or_default(), &[])
        }) {
            Ok(mutations) => boundary.middle = mutations,
            Err(error) => return faulted(error),
        }
        self.commit_plan(meta, source, boundary)
    }

    /// What a declaration does. While `waiting_after` names the players who
    /// have declared, another has still to declare, and only the blocks are recorded: what observes
    /// them sees all of them together, after the last declaration.
    fn block_declaration_mutations(
        &self,
        declared: Vec<BlockerAssignment>,
        waiting_after: &[PlayerId],
    ) -> Result<Vec<MagicEventKind>, EngineFault> {
        let before = self
            .active_flow()
            .combat
            .clone()
            .ok_or(EngineFault::CombatMissing)?;
        let mut after = before.clone();
        let event = self.state.next_event;
        after.blockers = declared;
        if !waiting_after.is_empty() {
            after.declared_defenders.extend(waiting_after);
            super::combat_blocker_count::mark_blocked(&mut after, event);
            after.record_blockers();
            return Ok(vec![MagicEventKind::CombatChanged {
                game: self.state.active_game_id(),
                flow: self.active_flow_id(),
                before: Some(before),
                after: Some(after),
            }]);
        }
        after.stage = CombatStage::BlockersDeclared;
        after.declared_defenders.clear();
        super::combat_blocker_count::mark_blocked(&mut after, event);
        let vanilla_combat =
            !crate::state::verifying_memos() && self.rules_query().has_vanilla_combat_battlefield();
        if vanilla_combat {
            after.blockers.retain(|blocker| {
                self.state
                    .objects()
                    .get(blocker.blocker)
                    .is_some_and(|object| {
                        matches!(
                            &object.role,
                            ObjectRole::Permanent(permanent)
                                if !permanent.phased_out
                                    && permanent.base_controller == blocker.controller
                        )
                    })
                    && self.is_plain_creature(blocker.blocker)
            });
        } else {
            after.blockers.retain(|blocker| {
                self.state.objects().get(blocker.blocker).is_some_and(|object| {
                    matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
                }) && self.controller(blocker.blocker) == Some(blocker.controller)
                    && self.is_current_creature(blocker.blocker)
            });
        }
        after.record_blockers();
        let mut history_mutations = self.combat_block_history_mutations(&after)?;
        history_mutations.extend(super::combat_opponents::record(self, &after)?);
        let no_combat_triggers = self.settled_isolated_combat_ready();
        let mut observed = if !no_combat_triggers
            && (self.pack.has_block_triggers() || !self.state.effects().is_empty())
        {
            super::delayed_destruction::combat_block_triggers(self, &after, event)?
        } else {
            Vec::new()
        };
        if !no_combat_triggers
            && (self.pack.has_unblocked_triggers() || !self.state.effects().is_empty())
        {
            observed.extend(super::combat_partition::observe_unblocked_attackers(
                self, &after, event,
            )?);
        }
        let trigger_mutations = if observed.is_empty() {
            Vec::new()
        } else {
            if self.pack.has_trigger_rules() {
                super::trigger_rule::apply_uncaused(self.rules_query(), &mut observed, 0)?;
            }
            self.retain_declaration_triggers(&mut observed)?;
            history_mutations.extend(super::trigger_once_each_turn::admit_queued(
                &self.state,
                self.query_environment(),
                &mut observed,
            )?);
            super::triggers::enqueue_triggers(&self.state, observed)?
        };
        let active = self.priority_starter();
        let mut mutations =
            Vec::with_capacity(2 + history_mutations.len() + trigger_mutations.len());
        mutations.push(MagicEventKind::CombatChanged {
            game: self.state.active_game_id(),
            flow: self.active_flow_id(),
            before: Some(before),
            after: Some(after),
        });
        mutations.extend(history_mutations);
        mutations.extend(trigger_mutations);
        mutations.push(self.combat_priority(active));
        Ok(mutations)
    }

    pub(super) fn paid_block_cost(
        &self,
        blocker: ObjectId,
        attackers: &[ObjectId],
    ) -> CombatCharge {
        let conditional_cost: u32 = self
            .static_restrictions(blocker)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|restriction| {
                match restriction {
                vizier_content_magic::StaticRestriction::CantBlockAttackerPowerAtLeastUnlessPaid {
                    minimum_power,
                    generic_cost,
                } => attackers
                    .iter()
                    .any(|attacker| {
                        self.power(*attacker)
                            .is_some_and(|power| power >= CheckedI64::new(minimum_power))
                    })
                    .then_some(generic_cost),
                _ => None,
            }
            })
            .fold(0_u32, u32::saturating_add);
        let tax = super::live_rules::tax(self, blocker, |kind, _| {
            kind == vizier_rules::CombatTax::Block
        })
        .unwrap_or_default();
        let printed = crate::state::characteristics::block_controller_mana_cost(
            &self.state,
            self.pack.catalog(),
            &self.characteristic_rules,
            blocker,
        )
        .unwrap_or(u32::MAX);
        let attacking_players = attackers
            .iter()
            .filter_map(|attacker| self.controller(*attacker))
            .collect::<BTreeSet<_>>();
        // A cost that cannot be read is a cost that nobody can pay.
        let against_controller = crate::state::characteristics::block_source_controller_charge(
            &self.state,
            self.pack.catalog(),
            &self.characteristic_rules,
            blocker,
            &attacking_players,
        )
        .unwrap_or_else(|_| CombatCharge::of(CombatCostUnit::GenericMana, u32::MAX));
        CombatCharge::of(
            CombatCostUnit::GenericMana,
            conditional_cost.saturating_add(printed),
        )
        .and(tax)
        .and(against_controller)
    }

    pub(super) fn combat_block_history_mutations(
        &self,
        combat: &CombatState,
    ) -> Result<Vec<MagicEventKind>, EngineFault> {
        let mut participated = smallvec::SmallVec::<[ObjectId; 16]>::new();
        participated.extend(combat.blockers.iter().map(|blocker| blocker.blocker));
        participated.extend(combat.attackers.iter().filter_map(|attacker| {
            matches!(attacker.block_status, BlockStatus::BecameBlocked { .. })
                .then_some(attacker.attacker)
        }));
        participated.sort_unstable();
        participated.dedup();
        let game = self.state.active_game_id();
        let flow = self.active_flow_id();
        let turn = self.active_flow().turn.turn;
        let timestamp = self.state.next_timestamp;
        let players = self
            .active_game()
            .players
            .keys()
            .copied()
            .collect::<smallvec::SmallVec<[PlayerId; 4]>>();
        let mut out = Vec::with_capacity(participated.len());
        for object in participated {
            let Some(state) = self.state.objects().get(object) else {
                continue;
            };
            if !matches!(state.role, ObjectRole::Permanent(_)) {
                continue;
            }
            let existing = state.designations.as_slice();
            let mut missing_players = smallvec::SmallVec::<[PlayerId; 4]>::new();
            for &player in &players {
                if !existing.iter().any(|designation| {
                    designation.kind == BLOCKED_SINCE_UPKEEP_DESIGNATION
                        && designation.value == TypedValue::Player(player)
                }) {
                    missing_players.push(player);
                }
            }
            let missing_this_turn = !existing
                .iter()
                .any(|designation| designation.kind == BLOCKED_THIS_TURN_DESIGNATION);
            let missing = missing_players.len() + usize::from(missing_this_turn);
            if missing == 0 {
                continue;
            }
            let mut next_id = existing
                .iter()
                .map(|designation| designation.id.0)
                .max()
                .unwrap_or(0);
            let mut after = Vec::with_capacity(existing.len() + missing);
            after.extend_from_slice(existing);
            for player in missing_players {
                next_id = next_id
                    .checked_add(1)
                    .ok_or(EngineFault::ProgramEvaluation)?;
                after.push(DesignationState {
                    id: DesignationOccurrenceId(next_id),
                    kind: BLOCKED_SINCE_UPKEEP_DESIGNATION,
                    slot: 0,
                    value: TypedValue::Player(player),
                    source: RulesSource::Rule(RuleTag(31)),
                    created_at: timestamp,
                    duration: Duration::Permanent,
                });
            }
            if missing_this_turn {
                next_id = next_id
                    .checked_add(1)
                    .ok_or(EngineFault::ProgramEvaluation)?;
                after.push(DesignationState {
                    id: DesignationOccurrenceId(next_id),
                    kind: BLOCKED_THIS_TURN_DESIGNATION,
                    slot: 0,
                    value: TypedValue::Bool(true),
                    source: RulesSource::Rule(RuleTag(31)),
                    created_at: timestamp,
                    duration: Duration::UntilEndOfTurn(TurnIdRef { game, flow, turn }),
                });
            }
            out.push(MagicEventKind::ObjectDesignationsChanged {
                object,
                before: state.designations.clone(),
                after: crate::state::SharedDesignationSet::from_vec(after),
            });
        }
        Ok(out)
    }

    pub(super) fn validate_attack_bands(
        &self,
        attackers: &[ObjectId],
        bands: &[AttackBand],
    ) -> Result<BTreeMap<ObjectId, BandId>, CommandRejection> {
        let attackers = attackers.iter().copied().collect::<BTreeSet<_>>();
        let mut assignments = BTreeMap::new();
        for (index, band) in bands.iter().enumerate() {
            if band.attackers.is_empty() {
                return Err(CommandRejection::IllegalAttacker);
            }
            let mut members = BTreeSet::new();
            let mut without_banding = 0_usize;
            let has_bands_with_other = band
                .attackers
                .iter()
                .any(|member| self.object_has_bands_with_other(*member));
            for member in &band.attackers {
                if !attackers.contains(member)
                    || !members.insert(*member)
                    || assignments.contains_key(member)
                {
                    return Err(CommandRejection::IllegalAttacker);
                }
                if !self.object_has_keyword(*member, "Banding") {
                    without_banding += 1;
                }
            }
            let id = u64::try_from(index)
                .ok()
                .and_then(|value| value.checked_add(1))
                .map(BandId)
                .ok_or(CommandRejection::IllegalAttacker)?;
            if has_bands_with_other {
                if !self.valid_bands_with_other(&band.attackers) {
                    return Err(CommandRejection::IllegalAttacker);
                }
                assignments.extend(members.into_iter().map(|member| (member, id)));
                continue;
            }
            if without_banding > 1 || without_banding == band.attackers.len() {
                return Err(CommandRejection::IllegalAttacker);
            }
            assignments.extend(members.into_iter().map(|member| (member, id)));
        }
        Ok(assignments)
    }

    pub(super) fn combat_damage(&mut self, meta: MagicCommandMeta) -> MagicOutcome {
        let Some(before_combat) = self.active_flow().combat.clone() else {
            return faulted(EngineFault::CombatMissing);
        };
        let (first_step_occurred, first_step_non_strikers) = if !crate::state::verifying_memos()
            && self.rules_query().has_vanilla_combat_battlefield()
        {
            (false, Vec::new())
        } else {
            let participants = combat_participants(&before_combat);
            let mut non_strikers = participants
                .iter()
                .copied()
                .filter(|object| !self.has_first_or_double_strike(*object))
                .collect::<Vec<_>>();
            let occurred = non_strikers.len() != participants.len();
            if !occurred {
                non_strikers.clear();
            }
            (occurred, non_strikers)
        };
        let (step, kind) = if first_step_occurred {
            (
                StepKind::FirstStrikeCombatDamage,
                DamageStepKind::FirstStrike,
            )
        } else {
            (StepKind::CombatDamage, DamageStepKind::Regular)
        };
        self.start_combat_damage_step(
            meta,
            before_combat,
            step,
            DamageStepState {
                kind,
                assignment_phase: crate::state::DamageAssignmentPhase::default(),
                first_step_occurred,
                first_step_non_strikers,
                assignments: Vec::new(),
            },
        )
    }

    pub(super) fn regular_combat_damage(&mut self, meta: MagicCommandMeta) -> MagicOutcome {
        let Some(before_combat) = self.active_flow().combat.clone() else {
            return faulted(EngineFault::CombatMissing);
        };
        let Some(first_step) = before_combat.damage_step.as_ref() else {
            return faulted(EngineFault::CombatDamageStepMissing);
        };
        if before_combat.stage != CombatStage::Damage
            || first_step.kind != DamageStepKind::FirstStrike
            || !first_step.first_step_occurred
            || self.active_flow().turn.step != Some(StepKind::FirstStrikeCombatDamage)
        {
            return faulted(EngineFault::CombatDamageStep);
        }
        let first_step_non_strikers = first_step.first_step_non_strikers.clone();
        self.start_combat_damage_step(
            meta,
            before_combat,
            StepKind::CombatDamage,
            DamageStepState {
                kind: DamageStepKind::Regular,
                assignment_phase: crate::state::DamageAssignmentPhase::default(),
                first_step_occurred: true,
                first_step_non_strikers,
                assignments: Vec::new(),
            },
        )
    }

    fn start_combat_damage_step(
        &mut self,
        meta: MagicCommandMeta,
        before_combat: vizier_core::Shared<CombatState>,
        step: StepKind,
        damage_step: DamageStepState,
    ) -> MagicOutcome {
        let rule = if before_combat.stage == CombatStage::BlockersDeclared {
            RuleTag(32)
        } else {
            RuleTag(36)
        };
        let mut mutations = vec![MagicEventKind::PriorityChanged {
            game: self.state.active_game_id(),
            flow: self.active_flow_id(),
            before: self.active_flow().priority.clone(),
            after: PriorityState::Unavailable,
        }];
        let before_turn = self.active_flow().turn.clone();
        let mut after_turn = before_turn.clone();
        after_turn.step = Some(step);
        after_turn.step_ordinal = match after_turn.step_ordinal.checked_add(1) {
            Some(value) => value,
            None => return faulted(EngineFault::StepOrdinalOverflow),
        };
        let transition = self.push_turn_transition(&mut mutations, before_turn, after_turn);
        let mut after_combat = before_combat.clone();
        after_combat.stage = CombatStage::Damage;
        after_combat.damage_step = Some(Box::new(damage_step));
        let mut calculation = std::borrow::Cow::Borrowed(&*self);
        let needs_assignment =
            match assignment_phase::open(&mut calculation, &mut after_combat, &mut mutations) {
                Ok(value) => value,
                Err(error) => return faulted(error.into_fault()),
            };
        let damage_assignments = if needs_assignment {
            Vec::new()
        } else {
            let (damage, assignments) = match calculation.combat_assignments(&after_combat) {
                Ok(value) => value,
                Err(error) => return faulted(error.into_fault()),
            };
            after_combat
                .damage_step
                .as_mut()
                .expect("damage step")
                .assignments = assignments;
            damage
        };
        let settled_damage = self.settled_isolated_combat_damage_ready();
        if !damage_assignments.is_empty() {
            let damage = DamageEvent {
                results: Vec::new(),
                assignments: damage_assignments,
                prevention: Vec::new(),
            };
            if settled_damage {
                mutations.push(MagicEventKind::DamageDealt(damage));
            } else {
                match calculation.damage_after_prevention(damage) {
                    Ok(super::prevention::DamageResolution::Complete {
                        damage,
                        mutations: mut prevention,
                    }) => {
                        mutations.append(&mut prevention);
                        if let Some(damage) = damage {
                            mutations.push(MagicEventKind::DamageDealt(damage));
                        }
                    }
                    Ok(super::prevention::DamageResolution::Choice(choice)) => {
                        return self.suspend_damage_order(
                            meta,
                            super::in_flight::InFlightSubject::CombatDamage,
                            &choice,
                        );
                    }
                    Err(error) => return faulted(error),
                }
            }
        }
        if matches!(
            self.in_flight.as_ref().map(|in_flight| &in_flight.stage),
            Some(super::in_flight::InFlightStage::DamageOrder { .. })
        ) {
            self.in_flight = None;
        }
        mutations.push(MagicEventKind::CombatChanged {
            game: self.state.active_game_id(),
            flow: self.active_flow_id(),
            before: Some(before_combat),
            after: Some(after_combat),
        });
        if !settled_damage
            && let Err(error) = self.append_scheduled_boundary(&transition, &mut mutations)
        {
            return faulted(error);
        }
        if needs_assignment {
            if settled_damage {
                return self.commit_settled_combat_events(
                    meta,
                    &RulesSource::Rule(rule),
                    mutations,
                );
            }
            self.commit(meta, RulesSource::Rule(rule), mutations)
        } else {
            if settled_damage
                && let Some(outcome) = self.try_commit_settled_combat_damage(
                    meta,
                    RulesSource::Rule(rule),
                    &mutations,
                    self.priority_starter(),
                )
            {
                return outcome;
            }
            self.commit_with_state_based(
                meta,
                RulesSource::Rule(rule),
                mutations,
                self.priority_starter(),
            )
        }
    }

    pub(super) fn assign_combat_damage(
        &mut self,
        meta: MagicCommandMeta,
        choices: &[CombatDamageChoice],
    ) -> MagicOutcome {
        let Some(before) = self.active_flow().combat.clone() else {
            return faulted(EngineFault::CombatMissing);
        };
        if !matches!(self.active_flow().priority, PriorityState::Unavailable)
            || !matches!(
                self.active_flow().turn.step,
                Some(StepKind::FirstStrikeCombatDamage | StepKind::CombatDamage)
            )
            || before.stage != CombatStage::Damage
        {
            return rejected(CommandRejection::CombatDamageAssignmentUnavailable);
        }
        let expected = match self.remaining_combat_damage_sources(&before, meta.player) {
            Ok(value) if !value.is_empty() => value,
            Ok(_) => return rejected(CommandRejection::CombatDamageAssignmentUnavailable),
            Err(error) => return faulted(error),
        };
        let submitted = choices
            .iter()
            .map(|choice| choice.source)
            .collect::<BTreeSet<_>>();
        if submitted.is_empty() || submitted.iter().any(|source| !expected.contains(source)) {
            return rejected(CommandRejection::IllegalCombatDamageAssignment);
        }
        let submitted = submitted.into_iter().collect::<Vec<_>>();
        let chosen = match self.validate_combat_damage_choices(&before, &submitted, choices) {
            Ok(value) => value,
            Err(CombatAssignmentError::Rejected(error)) => return rejected(error),
            Err(CombatAssignmentError::Faulted(error)) => return faulted(error),
        };
        let mut after = before.clone();
        after
            .damage_step
            .as_mut()
            .expect("validated damage step")
            .assignments
            .extend(chosen);
        let assigned = after
            .damage_step
            .as_ref()
            .expect("validated damage step")
            .assignments
            .iter()
            .map(|assignment| assignment.source)
            .collect::<BTreeSet<_>>();
        let required = match self.combat_damage_authorities(&after) {
            Ok(value) => value.into_keys().collect::<BTreeSet<_>>(),
            Err(error) => return faulted(error),
        };
        let mut mutations = Vec::new();
        let mut calculation = std::borrow::Cow::Borrowed(&*self);
        let needs_assignment = if required.is_subset(&assigned) {
            match assignment_phase::advance_attackers(&mut calculation, &mut after, &mut mutations)
            {
                Ok(value) => value,
                Err(error) => return faulted(error.into_fault()),
            }
        } else {
            true
        };
        let settled_damage = self.settled_isolated_combat_damage_ready();
        if needs_assignment {
            mutations.push(MagicEventKind::CombatChanged {
                game: self.state.active_game_id(),
                flow: self.active_flow_id(),
                before: Some(before),
                after: Some(after),
            });
            if settled_damage {
                return self.commit_settled_combat_events(
                    meta,
                    &RulesSource::Rule(RuleTag(35)),
                    mutations,
                );
            }
            return self.commit(meta, RulesSource::Rule(RuleTag(35)), mutations);
        }
        let (damage_assignments, assignments) = match calculation.combat_assignments(&after) {
            Ok(value) => value,
            Err(error) => return faulted(error.into_fault()),
        };
        after
            .damage_step
            .as_mut()
            .expect("validated damage step")
            .assignments = assignments;
        if !damage_assignments.is_empty() {
            let damage = DamageEvent {
                results: Vec::new(),
                assignments: damage_assignments,
                prevention: Vec::new(),
            };
            if settled_damage {
                mutations.push(MagicEventKind::DamageDealt(damage));
            } else {
                match calculation.damage_after_prevention(damage) {
                    Ok(super::prevention::DamageResolution::Complete {
                        damage,
                        mutations: mut prevention,
                    }) => {
                        mutations.append(&mut prevention);
                        if let Some(damage) = damage {
                            mutations.push(MagicEventKind::DamageDealt(damage));
                        }
                    }
                    Ok(super::prevention::DamageResolution::Choice(choice)) => {
                        return self.suspend_damage_order(
                            meta,
                            super::in_flight::InFlightSubject::CombatDamageAssignment,
                            &choice,
                        );
                    }
                    Err(error) => return faulted(error),
                }
            }
        }
        mutations.push(MagicEventKind::CombatChanged {
            game: self.state.active_game_id(),
            flow: self.active_flow_id(),
            before: Some(before),
            after: Some(after),
        });
        if matches!(
            self.in_flight.as_ref().map(|in_flight| &in_flight.stage),
            Some(super::in_flight::InFlightStage::DamageOrder { .. })
        ) {
            self.in_flight = None;
        }
        if settled_damage
            && let Some(outcome) = self.try_commit_settled_combat_damage(
                meta,
                RulesSource::Rule(RuleTag(35)),
                &mutations,
                self.priority_starter(),
            )
        {
            return outcome;
        }
        self.commit_with_state_based(
            meta,
            RulesSource::Rule(RuleTag(35)),
            mutations,
            self.priority_starter(),
        )
    }
}

pub(super) fn band_members(combat: &CombatState, attacker: ObjectId) -> Vec<ObjectId> {
    let band = combat
        .attackers
        .iter()
        .find(|assignment| assignment.attacker == attacker)
        .and_then(|assignment| assignment.band);
    combat
        .attackers
        .iter()
        .filter(|assignment| band.is_none() || assignment.band == band)
        .filter(|assignment| band.is_some() || assignment.attacker == attacker)
        .map(|assignment| assignment.attacker)
        .collect()
}
