use super::{
    BTreeMap, BTreeSet, BlockStatus, CheckedI64, CombatAssignmentError, CombatDamageAssignment,
    CombatDamageChoice, CombatDamageRecipient, CombatDamageTarget, CombatStage, CommandRejection,
    DamageDivision, DamageRecipient, DamageSourceAssignment, DamageStepKind, DefenderRef,
    EngineFault, MagicCommandMeta, MagicEngine, MagicEventKind, MagicOutcome, ObjectId,
    ObjectReference, ObjectRole, PlayerId, PriorityState, RuleTag, RulesSource, StateRevision,
    StepKind, faulted,
};
use crate::state::DamageAssignmentPhase;
use vizier_content_magic::{PermanentType, StaticRestriction};

impl MagicEngine {
    pub(in crate::game) fn combat_damage_assignment_amount(
        &self,
        object: ObjectId,
    ) -> Result<CheckedI64, EngineFault> {
        if self.rules_query().has_vanilla_combat_battlefield()
            && let Some(direct) = self.direct_vanilla_combat_power(object)
        {
            let value = nonnegative(CheckedI64::new(direct));
            if !crate::state::verifying_memos() {
                return Ok(value);
            }
            let full = self.combat_damage_assignment_amount_slow(object)?;
            assert_eq!(
                value, full,
                "direct vanilla combat power disagreed with full derivation"
            );
            return Ok(value);
        }
        self.combat_damage_assignment_amount_slow(object)
    }

    fn direct_vanilla_combat_power(&self, object: ObjectId) -> Option<i64> {
        let state = self.state.objects().get(object)?;
        let ObjectRole::Permanent(perm) = &state.role else {
            return None;
        };
        let card = state.representation.card_like()?;
        if card.copy.is_some() || card.face.face_down.is_some() {
            return None;
        }
        let face = self.pack.catalog().face(card.face.face)?;
        let Some(vizier_content_magic::NumberExpr::Constant(mut power)) = face.power else {
            return None;
        };
        let game = self.state.active_game_id();
        let pt_effects = crate::state::summarize_pure_layer7_pt_effects(
            &self.state,
            game,
            &self.characteristic_rules,
        )?;
        let delta = self.state.with_layer7_anthems(
            game,
            self.pack.catalog(),
            &self.characteristic_rules,
            |anthems| {
                let mut sum = 0_i64;
                for anthem in anthems {
                    if anthem.matches(object, perm.base_controller, &face.type_line, face.colors) {
                        sum = sum.checked_add(anthem.dp)?;
                    }
                }
                Some(sum)
            },
        )??;
        power = power.checked_add(delta)?;
        for eff in &pt_effects {
            if eff.target == object {
                power = power.checked_add(eff.dp)?;
            }
        }
        Some(power)
    }

    fn combat_damage_assignment_amount_slow(
        &self,
        object: ObjectId,
    ) -> Result<CheckedI64, EngineFault> {
        if self.assigns_no_combat_damage(object) {
            return Ok(CheckedI64::ZERO);
        }
        let uses_toughness = super::super::live_rules::binds(
            self,
            object,
            vizier_rules::LiveRule::AssignsDamageByToughness,
        ) || self
            .static_restrictions(object)
            .is_some_and(|restrictions| {
                restrictions.contains(&StaticRestriction::AssignCombatDamageUsingToughness)
            });
        let amount = if uses_toughness {
            self.toughness(object)
        } else {
            self.power(object)
        };
        amount.map(nonnegative).ok_or(EngineFault::CombatPower)
    }

    #[cfg(test)]
    pub(in crate::game) fn ambiguous_attackers(
        &self,
        combat: &crate::state::CombatState,
    ) -> Result<Vec<ObjectId>, EngineFault> {
        let attackers = combat
            .attackers
            .iter()
            .map(|assignment| assignment.attacker)
            .collect::<BTreeSet<_>>();
        Ok(self
            .combat_damage_authorities(combat)?
            .into_keys()
            .filter(|source| attackers.contains(source))
            .collect())
    }

    pub(in crate::game) fn end_combat_damage(&mut self, meta: MagicCommandMeta) -> MagicOutcome {
        let before_combat = self.active_flow().combat.clone();
        let allowed = match &before_combat {
            Some(combat) => {
                combat.stage == CombatStage::Damage
                    || (combat.stage == CombatStage::AttackersDeclared && !combat.had_attackers)
            }
            None => {
                self.active_player().is_none()
                    && self.active_flow().turn.step == Some(StepKind::DeclareAttackers)
            }
        };
        if !allowed {
            return faulted(EngineFault::CombatStage);
        }
        let mut after_combat = before_combat.clone();
        if let Some(combat) = &mut after_combat {
            combat.stage = CombatStage::Complete;
        }
        let before_turn = self.active_flow().turn.clone();
        let mut after_turn = before_turn.clone();
        after_turn.step = Some(StepKind::EndOfCombat);
        after_turn.step_ordinal = match after_turn.step_ordinal.checked_add(1) {
            Some(value) => value,
            None => return faulted(EngineFault::StepOrdinalOverflow),
        };
        let active = self.priority_starter();
        let settled = self.settled_isolated_phase_ready();
        let mut mutations = Vec::new();
        let transition = self.push_turn_transition(&mut mutations, before_turn, after_turn);
        mutations.push(MagicEventKind::CombatChanged {
            game: self.state.active_game_id(),
            flow: self.active_flow_id(),
            before: before_combat,
            after: after_combat,
        });
        if !settled && let Err(error) = self.append_scheduled_boundary(&transition, &mut mutations)
        {
            return faulted(error);
        }
        mutations.push(self.combat_priority(active));
        if settled {
            return self.commit_settled_isolated_events(
                meta,
                &RulesSource::Rule(RuleTag(33)),
                mutations,
            );
        }
        self.commit(meta, RulesSource::Rule(RuleTag(33)), mutations)
    }

    pub(in crate::game) fn combat_damage_authorities(
        &self,
        combat: &crate::state::CombatState,
    ) -> Result<BTreeMap<ObjectId, PlayerId>, EngineFault> {
        let sources = self.combat_damage_sources(combat)?;
        let phase = assignment_phase(combat)?;
        let mut authorities = BTreeMap::new();
        let vanilla = self.rules_query().has_vanilla_combat_battlefield();
        for attacker in combat
            .attackers
            .iter()
            .filter(|_| phase != DamageAssignmentPhase::Blockers)
        {
            if !sources.contains(&attacker.attacker) {
                continue;
            }
            let blockers = blockers_for_attacker(combat, attacker.attacker);
            if vanilla {
                if blockers.len() > 1
                    && self.combat_damage_assignment_amount(attacker.attacker)? > CheckedI64::ZERO
                {
                    authorities.insert(attacker.attacker, attacker.controller);
                }
                continue;
            }
            let power = self.combat_damage_assignment_amount(attacker.attacker)?;
            // Damage of another attacker can be the lethal damage of the one
            // blocker (rule 702.19b), so the whole power can trample over.
            let shared = |blocker: ObjectId| {
                combat.blockers.iter().any(|entry| {
                    entry.blocker == blocker
                        && entry
                            .attackers
                            .iter()
                            .any(|other| *other != attacker.attacker && sources.contains(other))
                })
            };
            let trample_choice = self.object_has_keyword(attacker.attacker, "Trample")
                && blockers.len() == 1
                && (power > self.lethal_damage_from(attacker.attacker, blockers[0])?
                    || shared(blockers[0]));
            if power == CheckedI64::ZERO {
                continue;
            }
            if self.assigns_as_unblocked(attacker.attacker) {
                continue;
            }
            if let Some(blocker) = combat.blockers.iter().find(|blocker| {
                blocker.attackers.contains(&attacker.attacker)
                    && (self.object_has_keyword(blocker.blocker, "Banding")
                        || self.bands_with_other_damage_authority(&blockers))
            }) {
                authorities.insert(attacker.attacker, blocker.controller);
            } else if blockers.len() > 1
                || trample_choice
                || self
                    .as_unblocked_defender(combat, attacker.attacker)
                    .is_some()
            {
                authorities.insert(attacker.attacker, attacker.controller);
            }
        }
        if !vanilla {
            self.defenders_assign(combat, &mut authorities);
        }
        for blocker in combat
            .blockers
            .iter()
            .filter(|_| phase != DamageAssignmentPhase::Attackers)
        {
            if sources.contains(&blocker.blocker)
                && blocker.attackers.len() > 1
                && self.combat_damage_assignment_amount(blocker.blocker)? > CheckedI64::ZERO
            {
                let authority = if vanilla {
                    blocker.controller
                } else {
                    combat
                        .attackers
                        .iter()
                        .find(|attacker| {
                            blocker.attackers.contains(&attacker.attacker)
                                && (self.object_has_keyword(attacker.attacker, "Banding")
                                    || self.bands_with_other_damage_authority(&blocker.attackers))
                        })
                        .map_or(blocker.controller, |attacker| attacker.controller)
                };
                authorities.insert(blocker.blocker, authority);
            }
        }
        Ok(authorities)
    }

    /// A player with a rule of their own divides the damage of each creature
    /// that attacks them, in place of the player who would (rule 510.1c).
    /// `authorities` holds the attackers only as this is called. A rule that
    /// cannot be read moves no choice.
    fn defenders_assign(
        &self,
        combat: &crate::state::CombatState,
        authorities: &mut BTreeMap<ObjectId, PlayerId>,
    ) {
        if authorities.is_empty() {
            return;
        }
        let query = self.rules_query();
        let Ok(live) = query.live_static_restrictions() else {
            return;
        };
        let defenders = live
            .iter()
            .filter(|rule| rule.restriction == StaticRestriction::DefenderAssignsAttackersDamage)
            .filter_map(|rule| rule.fixed_player.or_else(|| query.controller(rule.source)))
            .collect::<BTreeSet<_>>();
        for attacker in &combat.attackers {
            if let Some(DefenderRef::Player(defender)) = attacker.current_defender.as_ref()
                && defenders.contains(defender)
                && let Some(authority) = authorities.get_mut(&attacker.attacker)
            {
                *authority = *defender;
            }
        }
    }

    /// The creatures whose damage `player` divides now: none before the turn
    /// of `player`, as the players assign in APNAP order (rules 101.4 and
    /// 802.5). One pass of the assignments and one of the authorities.
    pub(in crate::game) fn remaining_combat_damage_sources(
        &self,
        combat: &crate::state::CombatState,
        player: PlayerId,
    ) -> Result<Vec<ObjectId>, EngineFault> {
        let assigned = combat
            .damage_step
            .as_ref()
            .ok_or(EngineFault::CombatDamageStep)?
            .assignments
            .iter()
            .map(|assignment| assignment.source)
            .collect::<BTreeSet<_>>();
        let waiting = self
            .combat_damage_authorities(combat)?
            .into_iter()
            .filter(|(source, _)| !assigned.contains(source))
            .collect::<Vec<_>>();
        let assigners = waiting
            .iter()
            .map(|(_, authority)| *authority)
            .collect::<BTreeSet<_>>();
        let next = self
            .players_in_apnap_order()
            .into_iter()
            .find(|player| assigners.contains(player));
        Ok(waiting
            .into_iter()
            .filter(|(_, authority)| *authority == player && next == Some(player))
            .map(|(source, _)| source)
            .collect())
    }

    /// The planeswalker or battle that a blocked attacker with trample
    /// attacks, which its excess damage can go to (rule 702.19b).
    pub(in crate::game) fn trampled_permanent(
        &self,
        combat: &crate::state::CombatState,
        source: ObjectId,
    ) -> Option<ObjectId> {
        let attacker = combat
            .attackers
            .iter()
            .find(|assignment| assignment.attacker == source)?;
        if attacker.block_status == BlockStatus::Unblocked
            || !self.object_has_keyword(source, "Trample")
        {
            return None;
        }
        match attacker.current_defender.as_ref()? {
            DefenderRef::Planeswalker(ObjectReference::Live(object))
            | DefenderRef::Battle(ObjectReference::Live(object)) => Some(*object),
            DefenderRef::Player(_)
            | DefenderRef::Planeswalker(ObjectReference::LastKnown(_))
            | DefenderRef::Battle(ObjectReference::LastKnown(_)) => None,
        }
    }

    pub(in crate::game) fn combat_damage_recipients(
        &self,
        combat: &crate::state::CombatState,
        source: ObjectId,
    ) -> (Vec<ObjectId>, Vec<PlayerId>) {
        if let Some(blocker) = combat
            .blockers
            .iter()
            .find(|assignment| assignment.blocker == source)
        {
            return (blocker.attackers.clone(), Vec::new());
        }
        let mut blockers = blockers_for_attacker(combat, source);
        if let Some(defender) = self.as_unblocked_defender(combat, source) {
            return match defender {
                DefenderRef::Player(player) => (blockers, vec![player]),
                DefenderRef::Planeswalker(ObjectReference::Live(object))
                | DefenderRef::Battle(ObjectReference::Live(object)) => {
                    blockers.push(object);
                    (blockers, Vec::new())
                }
                DefenderRef::Planeswalker(ObjectReference::LastKnown(_))
                | DefenderRef::Battle(ObjectReference::LastKnown(_)) => (blockers, Vec::new()),
            };
        }
        let players = combat
            .attackers
            .iter()
            .find(|assignment| assignment.attacker == source)
            .and_then(|assignment| assignment.current_defender.as_ref())
            .and_then(|defender| match defender {
                DefenderRef::Player(player) if self.object_has_keyword(source, "Trample") => {
                    Some(vec![*player])
                }
                DefenderRef::Player(_) | DefenderRef::Planeswalker(_) | DefenderRef::Battle(_) => {
                    None
                }
            })
            .unwrap_or_default();
        blockers.extend(self.trampled_permanent(combat, source));
        (blockers, players)
    }

    pub(super) fn combat_assignments(
        &self,
        combat: &crate::state::CombatState,
    ) -> Result<(Vec<DamageSourceAssignment>, Vec<CombatDamageAssignment>), CombatAssignmentError>
    {
        let assignments = self.collect_combat_assignments(combat)?;
        let damage = self
            .damage_events(&assignments)
            .map_err(CombatAssignmentError::Faulted)?;
        Ok((damage, assignments))
    }

    pub(super) fn collect_combat_assignments(
        &self,
        combat: &crate::state::CombatState,
    ) -> Result<Vec<CombatDamageAssignment>, CombatAssignmentError> {
        let damage_sources = self
            .combat_damage_sources(combat)
            .map_err(CombatAssignmentError::Faulted)?;
        let ambiguous = self
            .combat_damage_authorities(combat)
            .map_err(CombatAssignmentError::Faulted)?
            .into_keys()
            .collect::<BTreeSet<_>>();
        let step = combat
            .damage_step
            .as_ref()
            .ok_or(EngineFault::CombatDamageStep)
            .map_err(CombatAssignmentError::Faulted)?;
        let phase = step.assignment_phase;
        let locked_attackers = if phase == DamageAssignmentPhase::Blockers {
            combat
                .attackers
                .iter()
                .map(|attacker| attacker.attacker)
                .collect()
        } else {
            BTreeSet::new()
        };
        let mut supplied = BTreeMap::new();
        let mut assignments = Vec::new();
        for assignment in &step.assignments {
            if locked_attackers.contains(&assignment.source) {
                assignments.push(assignment.clone());
            } else {
                supplied.insert(assignment.source, assignment);
            }
        }
        if supplied.keys().copied().collect::<BTreeSet<_>>() != ambiguous {
            return Err(CombatAssignmentError::Rejected(
                CommandRejection::IncompleteCombatDamageAssignment,
            ));
        }
        for attacker in combat
            .attackers
            .iter()
            .filter(|_| phase != DamageAssignmentPhase::Blockers)
        {
            if !damage_sources.contains(&attacker.attacker) {
                continue;
            }
            let power = self
                .combat_damage_assignment_amount(attacker.attacker)
                .map_err(CombatAssignmentError::Faulted)?;
            if let Some(chosen) = supplied.get(&attacker.attacker) {
                assignments.push((*chosen).clone());
                continue;
            }
            let as_unblocked = self.assigns_as_unblocked(attacker.attacker);
            let blockers = if as_unblocked {
                Vec::new()
            } else {
                blockers_for_attacker(combat, attacker.attacker)
            };
            if blockers.is_empty() {
                if matches!(attacker.block_status, BlockStatus::Unblocked)
                    || as_unblocked
                    || self.object_has_keyword(attacker.attacker, "Trample")
                {
                    let Some(defender) = attacker.current_defender.clone() else {
                        // CR 506.4: still attacking, but no longer attacking a defender.
                        continue;
                    };
                    record_combat_division(
                        &mut assignments,
                        attacker.attacker,
                        CombatDamageRecipient::Defender(defender),
                        power,
                    );
                }
                continue;
            }
            self.record_automatic_attacker_damage(
                &mut assignments,
                attacker.attacker,
                &blockers,
                power,
            )
            .map_err(CombatAssignmentError::Faulted)?;
        }
        for blocker in combat
            .blockers
            .iter()
            .filter(|_| phase != DamageAssignmentPhase::Attackers)
        {
            if !damage_sources.contains(&blocker.blocker) {
                continue;
            }
            let Some(attacker) = blocker.attackers.first().copied() else {
                continue;
            };
            let power = self
                .combat_damage_assignment_amount(blocker.blocker)
                .map_err(CombatAssignmentError::Faulted)?;
            if let Some(chosen) = supplied.get(&blocker.blocker) {
                assignments.push((*chosen).clone());
            } else {
                record_combat_division(
                    &mut assignments,
                    blocker.blocker,
                    CombatDamageRecipient::Object(ObjectReference::Live(attacker)),
                    power,
                );
            }
        }
        Ok(assignments)
    }

    pub(super) fn validate_combat_damage_choices(
        &self,
        combat: &crate::state::CombatState,
        expected: &[ObjectId],
        choices: &[CombatDamageChoice],
    ) -> Result<Vec<CombatDamageAssignment>, CombatAssignmentError> {
        let expected = expected.iter().copied().collect::<BTreeSet<_>>();
        let mut supplied = BTreeMap::<ObjectId, Vec<&CombatDamageChoice>>::new();
        for choice in choices {
            if choice.amount < 0 || !expected.contains(&choice.source) {
                return Err(CombatAssignmentError::Rejected(
                    CommandRejection::IllegalCombatDamageAssignment,
                ));
            }
            supplied.entry(choice.source).or_default().push(choice);
        }
        if supplied.keys().copied().collect::<BTreeSet<_>>() != expected {
            return Err(CombatAssignmentError::Rejected(
                CommandRejection::IncompleteCombatDamageAssignment,
            ));
        }
        let mut assignments = Vec::new();
        let mut trampled = Vec::new();
        for source in expected {
            if let Some(assignment) =
                self.chosen_as_unblocked_damage(combat, source, &supplied[&source])
            {
                assignments.extend(assignment.map_err(CombatAssignmentError::Rejected)?);
                continue;
            }
            let (mut objects, players) = self.combat_damage_recipients(combat, source);
            if let Some(
                DefenderRef::Planeswalker(ObjectReference::Live(object))
                | DefenderRef::Battle(ObjectReference::Live(object)),
            ) = self.as_unblocked_defender(combat, source)
            {
                objects.retain(|recipient| *recipient != object);
            }
            let mut defender = players.first().copied().map(DefenderRef::Player);
            if let Some(permanent) = self.trampled_permanent(combat, source) {
                objects.retain(|recipient| *recipient != permanent);
                defender = combat
                    .attackers
                    .iter()
                    .find(|attacker| attacker.attacker == source)
                    .and_then(|attacker| attacker.current_defender.clone());
            }
            let power = self
                .combat_damage_assignment_amount(source)
                .map_err(CombatAssignmentError::Faulted)?;
            if defender.is_none()
                && combat.attackers.iter().any(|attacker| {
                    attacker.attacker == source && attacker.block_status == BlockStatus::Unblocked
                })
            {
                record_chosen_redirection(
                    &mut assignments,
                    source,
                    &objects,
                    power,
                    &supplied[&source],
                )
                .map_err(CombatAssignmentError::Rejected)?;
            } else if self
                .record_chosen_attacker_damage(
                    &mut assignments,
                    source,
                    &objects,
                    defender.as_ref(),
                    power,
                    &supplied[&source],
                )
                .map_err(CombatAssignmentError::Rejected)?
            {
                trampled.push((source, objects));
            }
        }
        self.require_lethal_before_trample(combat, &assignments, &trampled)?;
        Ok(assignments)
    }

    /// Rule 702.19b: an attacker assigns damage past its blockers only when
    /// each of them has lethal damage, counting the damage already marked and
    /// the damage that other attackers assign to it in the same step. A later
    /// assignment does not count. The work is linear in the assignments.
    fn require_lethal_before_trample(
        &self,
        combat: &crate::state::CombatState,
        chosen: &[CombatDamageAssignment],
        trampled: &[(ObjectId, Vec<ObjectId>)],
    ) -> Result<(), CombatAssignmentError> {
        if trampled.is_empty() {
            return Ok(());
        }
        // Total damage on each recipient, and whether some of it has deathtouch.
        let mut dealt = BTreeMap::<ObjectId, (CheckedI64, bool)>::new();
        let mut deal = |source: ObjectId, object: ObjectId, amount: CheckedI64| {
            let entry = dealt.entry(object).or_insert((CheckedI64::ZERO, false));
            entry.0 = entry
                .0
                .checked_add(amount)
                .unwrap_or(CheckedI64::new(i64::MAX));
            entry.1 |= amount > CheckedI64::ZERO && self.object_has_keyword(source, "Deathtouch");
        };
        let assigned = combat
            .damage_step
            .iter()
            .flat_map(|damage| &damage.assignments);
        for assignment in assigned.chain(chosen) {
            for division in &assignment.recipients {
                if let CombatDamageRecipient::Object(ObjectReference::Live(object)) =
                    division.recipient
                {
                    deal(assignment.source, object, division.amount);
                }
            }
        }
        // An attacker with one blocker and no choice assigns all to it.
        let choosers = self
            .combat_damage_authorities(combat)
            .map_err(CombatAssignmentError::Faulted)?;
        let sources = self
            .combat_damage_sources(combat)
            .map_err(CombatAssignmentError::Faulted)?;
        for attacker in &combat.attackers {
            if !sources.contains(&attacker.attacker) || choosers.contains_key(&attacker.attacker) {
                continue;
            }
            if let [blocker] = blockers_for_attacker(combat, attacker.attacker).as_slice() {
                let power = self
                    .combat_damage_assignment_amount(attacker.attacker)
                    .map_err(CombatAssignmentError::Faulted)?;
                deal(attacker.attacker, *blocker, power);
            }
        }
        for (_, blockers) in trampled {
            for blocker in blockers {
                let (total, deathtouch) = dealt
                    .get(blocker)
                    .copied()
                    .unwrap_or((CheckedI64::ZERO, false));
                let lethal = self
                    .lethal_damage(*blocker)
                    .map_err(CombatAssignmentError::Faulted)?;
                if !deathtouch && total < lethal {
                    return Err(CombatAssignmentError::Rejected(
                        CommandRejection::IllegalCombatDamageAssignment,
                    ));
                }
            }
        }
        Ok(())
    }

    pub(super) fn combat_damage_sources(
        &self,
        combat: &crate::state::CombatState,
    ) -> Result<BTreeSet<ObjectId>, EngineFault> {
        let damage = combat
            .damage_step
            .as_ref()
            .ok_or(EngineFault::CombatDamageStep)?;
        let participants = combat_participants(combat);
        Ok(participants
            .into_iter()
            .filter(|object| !self.assigns_no_combat_damage(*object))
            .filter(|object| match damage.kind {
                DamageStepKind::FirstStrike => !damage.first_step_non_strikers.contains(object),
                DamageStepKind::Regular if !damage.first_step_occurred => true,
                DamageStepKind::Regular => {
                    damage.first_step_non_strikers.contains(object)
                        || self.has_double_strike(*object)
                }
            })
            .collect())
    }

    fn assigns_no_combat_damage(&self, object: ObjectId) -> bool {
        super::super::rule_query_effect::restricts_object(
            self.rules_query(),
            super::super::rule_query_effect::ASSIGNS_NO_COMBAT_DAMAGE,
            object,
        )
    }

    pub(super) fn has_first_or_double_strike(&self, object: ObjectId) -> bool {
        self.object_has_keyword(object, "First strike")
            || self.object_has_keyword(object, "Double strike")
    }

    pub(super) fn has_double_strike(&self, object: ObjectId) -> bool {
        self.object_has_keyword(object, "Double strike")
    }

    pub(in crate::game) fn object_has_keyword(&self, object: ObjectId, keyword: &str) -> bool {
        if self.rules_query().has_vanilla_combat_battlefield()
            && self
                .state
                .objects()
                .get(object)
                .is_some_and(|state| matches!(state.role, ObjectRole::Permanent(_)))
        {
            if crate::state::verifying_memos() {
                let full = self
                    .pack
                    .catalog()
                    .registries
                    .keywords
                    .id_for(keyword)
                    .is_some_and(|id| {
                        self.current_characteristics_shared(object)
                            .is_ok_and(|characteristics| characteristics.keywords.contains(&id))
                    });
                assert!(
                    !full,
                    "vanilla-combat permanent unexpectedly had keyword {keyword}"
                );
            }
            return false;
        }
        let Some(keyword) = self.pack.catalog().registries.keywords.id_for(keyword) else {
            return false;
        };
        self.current_characteristics_shared(object)
            .is_ok_and(|characteristics| characteristics.keywords.contains(&keyword))
    }

    pub(super) fn record_chosen_attacker_damage(
        &self,
        assignments: &mut Vec<CombatDamageAssignment>,
        attacker: ObjectId,
        blockers: &[ObjectId],
        defender: Option<&DefenderRef>,
        power: CheckedI64,
        choices: &[&CombatDamageChoice],
    ) -> Result<bool, CommandRejection> {
        let trample = self.object_has_keyword(attacker, "Trample");
        let blocker_set = blockers.iter().copied().collect::<BTreeSet<_>>();
        let mut amounts = BTreeMap::new();
        let mut defender_amount = None;
        let mut total = CheckedI64::ZERO;
        for choice in choices {
            let amount = CheckedI64::new(choice.amount);
            match choice.recipient {
                CombatDamageTarget::Object(recipient) if blocker_set.contains(&recipient) => {
                    if amounts.insert(recipient, amount).is_some() {
                        return Err(CommandRejection::DuplicateCombatDamageRecipient);
                    }
                }
                CombatDamageTarget::Player(player)
                    if (trample
                        || (choice.amount == 0
                            && self.may_assign_combat_damage_as_unblocked(attacker)))
                        && matches!(defender, Some(DefenderRef::Player(id)) if *id == player) =>
                {
                    if defender_amount.replace(amount).is_some() {
                        return Err(CommandRejection::DuplicateCombatDamageRecipient);
                    }
                }
                CombatDamageTarget::Object(recipient)
                    if trample
                        && matches!(
                            defender,
                            Some(
                                DefenderRef::Planeswalker(ObjectReference::Live(id))
                                    | DefenderRef::Battle(ObjectReference::Live(id))
                            ) if *id == recipient
                        ) =>
                {
                    if defender_amount.replace(amount).is_some() {
                        return Err(CommandRejection::DuplicateCombatDamageRecipient);
                    }
                }
                CombatDamageTarget::Object(_) | CombatDamageTarget::Player(_) => {
                    return Err(CommandRejection::IllegalCombatDamageRecipient);
                }
            }
            total = total
                .checked_add(amount)
                .map_err(|_| CommandRejection::CombatDamageOverflow)?;
        }
        if amounts.len() != blockers.len() {
            return Err(CommandRejection::IncompleteCombatDamageAssignment);
        }
        if total != power {
            return Err(CommandRejection::CombatDamageTotal);
        }
        for blocker in blockers {
            record_combat_division(
                assignments,
                attacker,
                CombatDamageRecipient::Object(ObjectReference::Live(*blocker)),
                amounts[blocker],
            );
        }
        if let Some(amount) = defender_amount {
            let defender = defender
                .cloned()
                .ok_or(CommandRejection::IllegalCombatDamageRecipient)?;
            record_combat_division(
                assignments,
                attacker,
                CombatDamageRecipient::Defender(defender),
                amount,
            );
        }
        Ok(defender_amount.is_some_and(|amount| amount > CheckedI64::ZERO))
    }

    pub(super) fn record_automatic_attacker_damage(
        &self,
        assignments: &mut Vec<CombatDamageAssignment>,
        attacker: ObjectId,
        blockers: &[ObjectId],
        power: CheckedI64,
    ) -> Result<(), EngineFault> {
        if let [only] = blockers {
            record_combat_division(
                assignments,
                attacker,
                CombatDamageRecipient::Object(ObjectReference::Live(*only)),
                power,
            );
            return Ok(());
        }
        let (division, _) =
            vizier_engine::combat::ordered_damage(blockers, power.get(), true, |blocker| {
                self.lethal_damage_from(attacker, blocker)
                    .map(CheckedI64::get)
            })?;
        for (blocker, amount) in division {
            record_combat_division(
                assignments,
                attacker,
                CombatDamageRecipient::Object(ObjectReference::Live(blocker)),
                CheckedI64::new(amount),
            );
        }
        Ok(())
    }

    pub(in crate::game) fn damage_events(
        &self,
        assignments: &[CombatDamageAssignment],
    ) -> Result<Vec<DamageSourceAssignment>, EngineFault> {
        assignments
            .iter()
            .filter_map(|assignment| {
                let recipients = assignment
                    .recipients
                    .iter()
                    .filter(|division| division.amount > CheckedI64::ZERO)
                    .map(|division| match &division.recipient {
                        CombatDamageRecipient::Object(ObjectReference::Live(object)) => {
                            Ok(DamageRecipient::Object {
                                object: *object,
                                amount: division.amount,
                            })
                        }
                        CombatDamageRecipient::Defender(DefenderRef::Player(player)) => {
                            Ok(DamageRecipient::Player {
                                game: self.state.active_game_id(),
                                player: *player,
                                amount: division.amount,
                            })
                        }
                        CombatDamageRecipient::Defender(
                            DefenderRef::Planeswalker(ObjectReference::Live(object))
                            | DefenderRef::Battle(ObjectReference::Live(object)),
                        ) => Ok(DamageRecipient::Object {
                            object: *object,
                            amount: division.amount,
                        }),
                        CombatDamageRecipient::Object(ObjectReference::LastKnown(_))
                        | CombatDamageRecipient::Defender(
                            DefenderRef::Planeswalker(ObjectReference::LastKnown(_))
                            | DefenderRef::Battle(ObjectReference::LastKnown(_)),
                        ) => Err(EngineFault::UnsupportedCombatRecipient),
                    })
                    .collect::<Result<Vec<_>, _>>();
                match recipients {
                    Ok(recipients) if recipients.is_empty() => None,
                    Ok(recipients) => Some(Ok(DamageSourceAssignment {
                        source: ObjectReference::Live(assignment.source),
                        combat: true,
                        deathtouch: self.object_has_keyword(assignment.source, "Deathtouch"),
                        infect: None,
                        recipients,
                        exceptions: crate::state::DamageExceptions::default(),
                    })),
                    Err(error) => Some(Err(error)),
                }
            })
            .collect()
    }

    pub(in crate::game) fn lethal_damage(
        &self,
        object: ObjectId,
    ) -> Result<CheckedI64, EngineFault> {
        let characteristics = self
            .current_characteristics_shared(object)
            .map_err(|_| EngineFault::CombatToughness)?;
        let threshold = self
            .rules_query()
            .lethal_damage_threshold(object, characteristics.power, characteristics.toughness)?
            .ok_or(EngineFault::CombatToughness)?;
        let ObjectRole::Permanent(permanent) = &self
            .state
            .objects()
            .get(object)
            .ok_or(EngineFault::CombatBlocker)?
            .role
        else {
            return Err(EngineFault::CombatBlocker);
        };
        threshold
            .checked_sub(permanent.damage.marked)
            .map(nonnegative)
            .map_err(|_| EngineFault::CombatDamageStep)
    }

    pub(in crate::game) fn lethal_damage_from(
        &self,
        source: ObjectId,
        object: ObjectId,
    ) -> Result<CheckedI64, EngineFault> {
        let remaining = self.lethal_damage(object)?;
        if self.object_has_keyword(source, "Deathtouch") {
            Ok(remaining.min(CheckedI64::new(1)))
        } else {
            Ok(remaining)
        }
    }

    pub(in crate::game) fn power(&self, object: ObjectId) -> Option<CheckedI64> {
        self.current_characteristics_shared(object).ok()?.power
    }

    pub(in crate::game) fn toughness(&self, object: ObjectId) -> Option<CheckedI64> {
        self.current_characteristics_shared(object).ok()?.toughness
    }

    pub(in crate::game) fn can_attack(&self, object: ObjectId, player: PlayerId) -> bool {
        self.can_attack_base(object, player)
            && self
                .legal_defenders(player)
                .into_iter()
                .any(|defender| self.can_attack_defender(object, player, defender))
    }

    pub(in crate::game) fn can_attack_defender(
        &self,
        object: ObjectId,
        player: PlayerId,
        defender: PlayerId,
    ) -> bool {
        self.can_attack_base(object, player)
            && (self.can_attack_target(object, player, &DefenderRef::Player(defender))
                || super::super::attack_defenders::choices(self, player, defender)
                    .iter()
                    .any(|target| self.can_attack_target(object, player, target)))
    }

    pub(in crate::game) fn is_plain_creature(&self, object: ObjectId) -> bool {
        let Some(creature_type) = self.pack.creature_type() else {
            return false;
        };
        self.state.objects().get(object).is_some_and(|state| {
            state.representation.card_like().is_some_and(|card| {
                card.copy.is_none()
                    && card.face.face_down.is_none()
                    && self
                        .pack
                        .catalog()
                        .face(card.face.face)
                        .is_some_and(|face| face.type_line.card_types.contains(&creature_type))
            })
        })
    }

    pub(in crate::game) fn can_attack_target(
        &self,
        object: ObjectId,
        player: PlayerId,
        target: &DefenderRef,
    ) -> bool {
        let Some(defender) = super::super::attack_defenders::defending_player(self, player, target)
        else {
            return false;
        };
        if !crate::state::verifying_memos() && self.rules_query().has_vanilla_combat_battlefield() {
            return self.can_attack_base(object, player);
        }
        self.can_attack_base(object, player)
            && super::super::attack_direction::allows(self.rules_query(), player, defender, target)
            && self.static_restrictions_allow_attack(object, defender, target)
            // "You can't be attacked" protects the player alone, not their
            // planeswalkers or battles (rule 508.1b).
            && (!matches!(target, DefenderRef::Player(_))
                || super::super::skip_replacement::attacker_allowed(self, object, defender))
            && !super::super::live_rules::prohibits_defender(self, object, defender, target)
            && crate::state::cant_attack_source_controller(
                &self.state,
                self.pack.catalog(),
                &self.characteristic_rules,
                object,
                defender,
                matches!(target, DefenderRef::Planeswalker(_)),
            )
            .is_ok_and(|prohibited| !prohibited)
    }

    fn can_attack_base(&self, object: ObjectId, player: PlayerId) -> bool {
        let Some(state) = self.state.objects().get(object) else {
            return false;
        };
        let ObjectRole::Permanent(permanent) = &state.role else {
            return false;
        };
        if permanent.tapped || permanent.phased_out {
            return false;
        }
        if !crate::state::verifying_memos() && self.rules_query().has_vanilla_combat_battlefield() {
            return permanent.base_controller == player
                && self.continuously_controlled_since_controllers_turn(object, player)
                && self.is_plain_creature(object);
        }
        self.controller(object) == Some(player)
            && !super::super::rule_query_effect::attack_prohibited(self, object)
            && (self.continuously_controlled_since_controllers_turn(object, player)
                || self.object_has_keyword(object, "Haste")
                || crate::state::can_attack_as_though_haste(
                    &self.state,
                    self.pack.catalog(),
                    &self.characteristic_rules,
                    object,
                )
                .unwrap_or(false))
            && self.defender_allows_attack(object)
            && self.is_current_creature(object)
    }

    fn defender_allows_attack(&self, object: ObjectId) -> bool {
        !self.object_has_keyword(object, "Defender")
            || crate::state::can_attack_as_though_no_defender(
                &self.state,
                self.pack.catalog(),
                &self.characteristic_rules,
                object,
            )
            .unwrap_or(false)
            || super::super::unblockable::can_attack_as_though_no_defender(self, object)
            || super::super::live_rules::binds(
                self,
                object,
                vizier_rules::LiveRule::IgnoresDefender,
            )
    }

    pub(crate) fn can_block(&self, object: ObjectId, player: PlayerId) -> bool {
        let Some(state) = self.state.objects().get(object) else {
            return false;
        };
        let ObjectRole::Permanent(permanent) = &state.role else {
            return false;
        };
        // Preserve the complete-state fast rejection path before deriving any
        // characteristics or consulting restriction effects.
        if permanent.tapped || permanent.phased_out {
            return false;
        }
        if !crate::state::verifying_memos() && self.rules_query().has_vanilla_combat_battlefield() {
            return permanent.base_controller == player && self.is_plain_creature(object);
        }
        let Some(controller) = self.controller(object) else {
            return false;
        };
        if controller != player {
            return false;
        }
        crate::game::blocking_predicates::blocker_available(
            crate::game::blocking_predicates::BlockerFacts {
                controller,
                is_creature: self.is_current_creature(object),
                tapped: permanent.tapped,
                phased_out: permanent.phased_out,
            },
            player,
            || {
                super::super::rule_query_effect::restricts_object(
                    self,
                    super::super::rule_query_effect::CANT_BLOCK,
                    object,
                ) || super::super::live_rules::prohibits_block(self, object)
            },
        )
    }

    pub(in crate::game) fn block_capacity(&self, blocker: ObjectId) -> usize {
        if !crate::state::verifying_memos() && self.rules_query().has_vanilla_combat_battlefield() {
            return 1;
        }
        if super::super::forced_blocking::grants_unlimited_block_capacity(self, blocker)
            || crate::state::can_block_any_number(
                &self.state,
                self.pack.catalog(),
                &self.characteristic_rules,
                blocker,
            )
            .unwrap_or(false)
        {
            return usize::MAX;
        }
        let restrictions = self.static_restrictions(blocker).unwrap_or_default();
        if restrictions.contains(&StaticRestriction::CanBlockAnyNumber) {
            return usize::MAX;
        }
        let additional = restrictions
            .into_iter()
            .filter_map(|restriction| match restriction {
                StaticRestriction::AdditionalBlockCapacity { additional } => {
                    Some(usize::from(additional))
                }
                StaticRestriction::BlockCapacityPerEquipment => {
                    Some(self.attached_equipment_count(blocker))
                }
                _ => None,
            })
            .fold(0_usize, usize::saturating_add);
        1_usize.saturating_add(additional)
    }

    fn attached_equipment_count(&self, blocker: ObjectId) -> usize {
        let Some(equipment) = self.pack.catalog().registries.subtypes.id_for("Equipment") else {
            return 0;
        };
        let Ok(attachments) = self
            .state
            .attachment_sources(self.state.active_game_id(), blocker)
        else {
            return 0;
        };
        let battlefield = self.objects_in(self.location(crate::state::ZoneKind::Battlefield, None));
        attachments
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|attachment| {
                battlefield.contains(attachment)
                    && matches!(
                        self.state.objects().get(*attachment).map(|object| &object.role),
                        Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out
                    )
                    && self
                        .current_characteristics_shared(*attachment)
                        .is_ok_and(|current| current.type_line.subtypes.contains(&equipment))
            })
            .count()
    }

    /// Whether `blocker` may block `attacker` under every restriction the
    /// engine knows. A board's worth of pairs is asked of one
    /// [`super::super::block_oracle::BlockOracle`], which remembers each
    /// object's facts; this is the oracle's answer for one pair.
    pub(in crate::game) fn can_block_attacker(
        &self,
        blocker: ObjectId,
        attacker: ObjectId,
    ) -> bool {
        if !crate::state::verifying_memos()
            && self.rules_query().has_vanilla_combat_battlefield()
            && self
                .state
                .objects()
                .get(blocker)
                .is_some_and(|object| matches!(object.role, ObjectRole::Permanent(_)))
            && self
                .state
                .objects()
                .get(attacker)
                .is_some_and(|object| matches!(object.role, ObjectRole::Permanent(_)))
        {
            return true;
        }
        self.block_oracle().can_block(blocker, attacker)
    }

    pub(in crate::game) fn blocker_has_permanent_types(
        &self,
        blocker: &crate::state::CurrentCharacteristics,
        permanent_types: &[PermanentType],
    ) -> bool {
        permanent_types.iter().all(|permanent_type| {
            self.pack
                .catalog()
                .registries
                .card_types
                .id_for(permanent_type.oracle_name())
                .is_some_and(|card_type| blocker.type_line.card_types.contains(&card_type))
        })
    }

    fn static_restrictions_allow_attack(
        &self,
        attacker: ObjectId,
        defending_player: PlayerId,
        target: &DefenderRef,
    ) -> bool {
        let previous_controller_turn = self
            .controller(attacker)
            .and_then(|controller| self.rules_query().previous_completed_turn(controller));
        if !crate::state::cant_attack_if_attacked_during_controllers_last_turn(
            &self.state,
            self.pack.catalog(),
            &self.characteristic_rules,
            attacker,
            previous_controller_turn,
        )
        .is_ok_and(|prohibited| !prohibited)
        {
            return false;
        }
        let Some(restrictions) = self.static_restrictions(attacker) else {
            return true;
        };
        restrictions
            .into_iter()
            .all(|restriction| match restriction {
                StaticRestriction::CantAttackUnlessDefenderControlsBasicLand { land_type } => {
                    self.controls_land_subtype(defending_player, land_type.oracle_name())
                }
                StaticRestriction::CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast {
                    minimum_power,
                } => {
                    !self.controls_untapped_creature_power_at_least(defending_player, minimum_power)
                }
                StaticRestriction::CantAttack => false,
                // Attacking a planeswalker or a battle is not attacking the
                // player (rule 508.3e).
                StaticRestriction::CantAttackOwner => {
                    super::super::attack_ban::allows_owner(self.rules_query(), attacker, target)
                }
                StaticRestriction::CantAttackOwnerOrPlaneswalkers => {
                    super::super::attack_ban::allows_owner_or_planeswalkers(
                        self.rules_query(),
                        attacker,
                        target,
                        defending_player,
                    )
                }
                StaticRestriction::CantAttackPlayerItAttacked => {
                    super::super::attack_ban::allows_again(self.rules_query(), attacker, target)
                }
                StaticRestriction::ByPlayer {
                    rule,
                    predicate,
                    operands,
                    you,
                } => !super::super::combat_player_rule::forbids_attack(
                    self,
                    (rule, predicate.as_ref(), &operands),
                    you,
                    defending_player,
                ),
                StaticRestriction::IncreaseLifeGain { .. }
                | StaticRestriction::MultiplyLifeGain { .. }
                | StaticRestriction::OpponentDiscardToBattlefield { .. }
                | StaticRestriction::Dredge { .. }
                | StaticRestriction::CantBlock
                | StaticRestriction::CanBlockOnlyFlying
                | StaticRestriction::CantActivateAbilities
                | StaticRestriction::CantBlockAttackerPowerAtLeast { .. }
                | StaticRestriction::CantBlockAttackerColorPowerAtLeast { .. }
                | StaticRestriction::CantBlockAttackerPowerAtLeastUnlessPaid { .. }
                | StaticRestriction::AttacksEachCombatIfAble
                | StaticRestriction::AssignCombatDamageUsingToughness
                | StaticRestriction::LethalDamageUsesPower
                | StaticRestriction::CantBeBlocked
                | StaticRestriction::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent
                | StaticRestriction::CantBeBlockedByWalls
                | StaticRestriction::BlockableOnlyByWallsOrFlying
                | StaticRestriction::ProtectionFromArtifacts
                | StaticRestriction::ProtectionFromInstants
                | StaticRestriction::CantBeBlockedByBlockerPowerAtLeast { .. }
                | StaticRestriction::BlockedOnlyByAll
                | StaticRestriction::CantBeBlockedExceptByThreeOrMore
                | StaticRestriction::CantBeBlockedByMoreThanOne
                | StaticRestriction::CantBeBlockedByGreaterPower
                | StaticRestriction::MayAssignCombatDamageAsUnblocked
                | StaticRestriction::AttackingPlayerChoosesBlocks
                | StaticRestriction::AttackInChosenDirection(_)
                | StaticRestriction::DefenderAssignsAttackersDamage
                | StaticRestriction::CantBeBlockedByLowerPower
                | StaticRestriction::CantBeBlockedByBlockerPowerAtMost { .. }
                | StaticRestriction::TapPowerBonus { .. }
                | StaticRestriction::AdditionalBlockCapacity { .. }
                | StaticRestriction::BlockCapacityPerEquipment
                | StaticRestriction::CanBlockAnyNumber
                | StaticRestriction::DoesNotUntapDuringControllersUntapStep { .. }
                | StaticRestriction::MayChooseNotToUntapSource
                | StaticRestriction::UntapMaximum { .. }
                | StaticRestriction::PlayersSkipUntapSteps
                | StaticRestriction::CantPhaseIn
                | StaticRestriction::CantPhaseOut
                | StaticRestriction::OptionalSkipTurnWhileTapped
                | StaticRestriction::RevealFirstDraw { .. }
                | StaticRestriction::OptionalSkipDrawDuringDrawStep
                | StaticRestriction::SkipDrawDuringDrawStep
                | StaticRestriction::OptionalSkipDrawStepGainLife { .. }
                | StaticRestriction::MaximumHandSize { .. }
                | StaticRestriction::EffectDiscardMayTopdeck
                | StaticRestriction::ControllerDamageKeepsLife
                | StaticRestriction::ControllerGainsLifeFromRadiation
                | StaticRestriction::ControllerHasHexproof
                | StaticRestriction::PlayersHaveHexproof
                | StaticRestriction::ControllerIgnoresOpponentsHexproof
                | StaticRestriction::ControllerIgnoresOpponentsCreatureHexproof
                | StaticRestriction::ControllerHasShroud
                | StaticRestriction::TapOthersForMana { .. }
                | StaticRestriction::ControllerHasProtection(_)
                | StaticRestriction::GraveyardCardsCantBeTargeted
                | StaticRestriction::KeepsUnspentMana { .. }
                | StaticRestriction::UnspentManaBecomes { .. }
                | StaticRestriction::ControllerDevotionBonus { .. }
                | StaticRestriction::AdditionalVote { .. }
                | StaticRestriction::CantLoseForLifeTotal
                | StaticRestriction::ControllerPlaneswalkersKeepZeroLoyalty
                | StaticRestriction::ReplaceGameLossWithBody
                | StaticRestriction::ReplaceActionWithBody { .. }
                | StaticRestriction::PlayersCantGainLife
                | StaticRestriction::ReplaceLifeGainWithDraw
                | StaticRestriction::RedirectUnblockedCombatDamageToSource
                | StaticRestriction::DamageInterception { .. }
                | StaticRestriction::CantBeBlockedByPermanentTypes { .. }
                | StaticRestriction::CantBeBlockedByColors { .. }
                | StaticRestriction::CantBeBlockedByKeyword { .. }
                | StaticRestriction::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand {
                    ..
                }
                | StaticRestriction::LandwalkSubtype { .. }
                | StaticRestriction::LandwalkLandQuality(_)
                | StaticRestriction::SnowLandwalkSubtype { .. }
                | StaticRestriction::LandwalkDoesNotApply
                | StaticRestriction::CantCastSpellsOrPlayLandsFromOriginalExpansion { .. }
                | StaticRestriction::SpellLimitPerTurn { .. }
                | StaticRestriction::DrawLimitPerTurn { .. }
                | StaticRestriction::SkipExtraTurns { .. }
                | StaticRestriction::PlayersCantPlayLands
                | StaticRestriction::LandsCantEnterBattlefield
                | StaticRestriction::SplitSecond
                | StaticRestriction::TriggerRule
                | StaticRestriction::CastOnlyIf
                | StaticRestriction::HeldAsCast
                | StaticRestriction::FlashIfCondition
                | StaticRestriction::GraveyardExile(_)
                | StaticRestriction::FlashWithCleanupSacrifice
                | StaticRestriction::SpellCantBeCountered
                | StaticRestriction::SpellPaidOnlyWith(_)
                | StaticRestriction::ControllerCreatureSpellsCantBeCountered
                | StaticRestriction::DoubleDamageFromControlledOddManaSources
                | StaticRestriction::OpponentsCantCastSpellsDuringControllersTurn
                | StaticRestriction::OpponentsCantCastSpellsWithManaValueAtMost { .. }
                | StaticRestriction::DescribedBlock { .. }
                | StaticRestriction::Prohibition { .. }
                | StaticRestriction::SpellRule { .. }
                | StaticRestriction::CastingAbility(_)
                | StaticRestriction::OpponentsPermanentTypesEnterTapped { .. }
                | StaticRestriction::PermanentsEnterTapped
                | StaticRestriction::PermanentTypesEnterTapped { .. }
                | StaticRestriction::PlayWithHandRevealed
                | StaticRestriction::ReplaceDrawWithRevealTopCreature
                | StaticRestriction::PlayersHandsRevealed
                | StaticRestriction::OpponentsHandsRevealed
                | StaticRestriction::PlayersTopCardsRevealed
                | StaticRestriction::RevealedDrawDeniableForLife { .. }
                | StaticRestriction::DamageSourceColorOverride { .. }
                | StaticRestriction::OpponentsMustChooseFlagbearer
                | StaticRestriction::DamageRule(_)
                | StaticRestriction::DrawRule(_)
                | StaticRestriction::CountRule(_)
                | StaticRestriction::DyingSourceToLibrary { .. }
                | StaticRestriction::SourceToLibraryShuffled
                | StaticRestriction::SourceLeavesBattlefieldExile
                | StaticRestriction::CountersFollowBetweenZones
                | StaticRestriction::RegeneratesWhenDestroyed
                | StaticRestriction::CountersReplaceDestruction
                | StaticRestriction::RollExtraDie
                | StaticRestriction::ReplaceLifeGain { .. }
                | StaticRestriction::CantBlockUnlessOtherCreaturesBlock { .. }
                | StaticRestriction::CantAttackUnlessOtherCreaturesAttack { .. }
                | StaticRestriction::AuraSacrificeForIndestructible
                | StaticRestriction::EnchantedCreatureWouldDieReturnToHand => true,
            })
    }

    pub(in crate::game) fn static_restrictions(
        &self,
        object: ObjectId,
    ) -> Option<Vec<StaticRestriction>> {
        self.static_restrictions_for_player(object, None)
    }

    pub(in crate::game) fn static_restrictions_for_player(
        &self,
        object: ObjectId,
        player: Option<PlayerId>,
    ) -> Option<Vec<StaticRestriction>> {
        // An emblem is no permanent and has no rule about itself (rule
        // 114.3).
        if self.emblem_source(object).is_some()
            || (!crate::state::verifying_memos()
                && self.rules_query().has_static_free_battlefield()
                && self
                    .state
                    .objects()
                    .get(object)
                    .is_some_and(|state| matches!(state.role, ObjectRole::Permanent(_))))
        {
            return Some(Vec::new());
        }
        let characteristics = self.current_characteristics_shared(object).ok()?;
        let mut restrictions = Vec::new();
        // Each instance of a granted rule, such as a tax to attack, applies.
        let instances = self
            .rules_query()
            .ability_instances(object, &characteristics.abilities, |ability| {
                self.pack
                    .ability_static_restrictions(ability)
                    .next()
                    .is_some()
            })
            .ok()?;
        for ability in instances {
            let mut rules = self.pack.ability_static_restrictions(ability).peekable();
            if rules.peek().is_none()
                || !self
                    .rules_query()
                    .static_guard_holds(object, ability.programs.condition)
                    .ok()?
            {
                continue;
            }
            restrictions.extend(rules.map(|(_, restriction)| {
                crate::game::text_words::static_restriction(
                    self,
                    &ObjectReference::Live(object),
                    restriction.clone(),
                )
            }));
        }
        restrictions.extend(super::super::unblockable::timed_object_rules(
            self.rules_query(),
            object,
        ));
        if super::super::live_rules::binds(self, object, vizier_rules::LiveRule::CantBeBlocked) {
            restrictions.push(StaticRestriction::CantBeBlocked);
        }
        restrictions.extend(
            match player {
                Some(player) => crate::state::combat_participation_restrictions_for_player(
                    &self.state,
                    self.pack.catalog(),
                    &self.characteristic_rules,
                    object,
                    Some(player),
                ),
                None => crate::state::combat_participation_restrictions(
                    &self.state,
                    self.pack.catalog(),
                    &self.characteristic_rules,
                    object,
                ),
            }
            .ok()?,
        );
        Some(restrictions)
    }

    pub(in crate::game) fn controls_land_subtype(&self, player: PlayerId, subtype: &str) -> bool {
        let Some(land) = self.pack.catalog().registries.card_types.id_for("Land") else {
            return false;
        };
        let Some(subtype) = self.pack.catalog().registries.subtypes.id_for(subtype) else {
            return false;
        };
        self.objects_in(self.location(crate::state::ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .any(|object| {
                self.current_characteristics_shared(object)
                    .is_ok_and(|current| {
                        current.controller == Some(player)
                            && current.type_line.card_types.contains(&land)
                            && current.type_line.subtypes.contains(&subtype)
                    })
            })
    }

    pub(in crate::game) fn controls_snow_land_subtype(
        &self,
        player: PlayerId,
        subtype: &str,
    ) -> bool {
        let Some(land) = self.pack.catalog().registries.card_types.id_for("Land") else {
            return false;
        };
        let Some(subtype) = self.pack.catalog().registries.subtypes.id_for(subtype) else {
            return false;
        };
        let Some(snow) = self.pack.snow_type() else {
            return false;
        };
        self.objects_in(self.location(crate::state::ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .any(|object| {
                self.current_characteristics_shared(object)
                    .is_ok_and(|current| {
                        current.controller == Some(player)
                            && current.type_line.card_types.contains(&land)
                            && current.type_line.subtypes.contains(&subtype)
                            && current.type_line.supertypes.contains(&snow)
                    })
            })
    }

    fn controls_untapped_creature_power_at_least(
        &self,
        player: PlayerId,
        minimum_power: i64,
    ) -> bool {
        self.objects_in(self.location(crate::state::ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .any(|object| {
                let Some(state) = self.state.objects().get(object) else {
                    return false;
                };
                let ObjectRole::Permanent(permanent) = &state.role else {
                    return false;
                };
                !super::super::detain::is_detained(self, object)
                    && !permanent.tapped
                    && self.controller(object) == Some(player)
                    && self.is_current_creature(object)
                    && self
                        .power(object)
                        .is_some_and(|power| power >= CheckedI64::new(minimum_power))
            })
    }

    pub(in crate::game) fn combat_priority(&self, holder: PlayerId) -> MagicEventKind {
        MagicEventKind::PriorityChanged {
            game: self.state.active_game_id(),
            flow: self.active_flow_id(),
            before: self.active_flow().priority.clone(),
            after: PriorityState::Window {
                holder,
                started_with: holder,
                passed: Vec::new(),
                revision: StateRevision(self.state.revision.0 + 1),
            },
        }
    }
}

fn record_chosen_redirection(
    assignments: &mut Vec<CombatDamageAssignment>,
    source: ObjectId,
    redirectors: &[ObjectId],
    power: CheckedI64,
    choices: &[&CombatDamageChoice],
) -> Result<(), CommandRejection> {
    let [choice] = choices else {
        return Err(CommandRejection::IncompleteCombatDamageAssignment);
    };
    let CombatDamageTarget::Object(recipient) = choice.recipient else {
        return Err(CommandRejection::IllegalCombatDamageRecipient);
    };
    if !redirectors.contains(&recipient) {
        return Err(CommandRejection::IllegalCombatDamageRecipient);
    }
    let amount = CheckedI64::new(choice.amount);
    if amount != power {
        return Err(CommandRejection::CombatDamageTotal);
    }
    record_combat_division(
        assignments,
        source,
        CombatDamageRecipient::Object(ObjectReference::Live(recipient)),
        amount,
    );
    Ok(())
}

pub(super) fn record_combat_division(
    assignments: &mut Vec<CombatDamageAssignment>,
    source: ObjectId,
    recipient: CombatDamageRecipient,
    amount: CheckedI64,
) {
    if let Some(assignment) = assignments
        .iter_mut()
        .find(|assignment| assignment.source == source)
    {
        assignment
            .recipients
            .push(DamageDivision { recipient, amount });
    } else {
        assignments.push(CombatDamageAssignment {
            source,
            recipients: vec![DamageDivision { recipient, amount }],
        });
    }
}

fn assignment_phase(
    combat: &crate::state::CombatState,
) -> Result<DamageAssignmentPhase, EngineFault> {
    combat
        .damage_step
        .as_ref()
        .map(|step| step.assignment_phase)
        .ok_or(EngineFault::CombatDamageStep)
}

pub(super) fn combat_participants(combat: &crate::state::CombatState) -> Vec<ObjectId> {
    combat
        .attackers
        .iter()
        .map(|attacker| attacker.attacker)
        .chain(combat.blockers.iter().map(|blocker| blocker.blocker))
        .collect()
}

fn blockers_for_attacker(combat: &crate::state::CombatState, attacker: ObjectId) -> Vec<ObjectId> {
    combat
        .blockers
        .iter()
        .filter(|blocker| blocker.attackers.contains(&attacker))
        .map(|blocker| blocker.blocker)
        .collect()
}

pub(super) fn nonnegative(value: CheckedI64) -> CheckedI64 {
    if value < CheckedI64::ZERO {
        CheckedI64::ZERO
    } else {
        value
    }
}
