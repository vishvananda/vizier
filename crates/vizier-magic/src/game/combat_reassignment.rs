use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::TargetPredicate;
use vizier_core::{EventSeq, ObjectId, PlayerId};
use vizier_rules::{ActionKind, Operation};

use super::command::{BoundaryPlan, faulted};
use super::resolve::{InstantResolutionEffects, start_resolving, stop_resolving};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    BlockOrigin, BlockStatus, BlockerAssignment, CombatState, MagicEventKind, ObjectReference,
    ObjectRole, RulesSource, StackAbilityState, TargetRef, ZoneChangeRequest, remove_from_combat,
};

struct ReassignmentContext {
    target: ObjectId,
    target_controller: PlayerId,
    candidates: Vec<ObjectId>,
}

impl MagicEngine {
    pub(super) fn resolve_blocks_between_attackers(
        &mut self,
        meta: MagicCommandMeta,
        stack_object: ObjectId,
        ability: &StackAbilityState,
        first: &TargetRef,
        second: &TargetRef,
    ) -> MagicOutcome {
        let (TargetRef::Object(first), TargetRef::Object(second)) = (first, second) else {
            return faulted(EngineFault::ProgramEvaluation);
        };
        if first == second {
            return faulted(EngineFault::ProgramEvaluation);
        }
        let Some(before) = self.active_flow().combat.clone() else {
            return faulted(EngineFault::CombatMissing);
        };
        if before.blockers.iter().any(|entry| entry.blocker == *first)
            && before.blockers.iter().any(|entry| entry.blocker == *second)
        {
            return self.resolve_blocks_between_blockers(
                meta,
                stack_object,
                ability,
                *first,
                *second,
            );
        }
        if self.active_flow().turn.step != Some(crate::state::StepKind::DeclareBlockers)
            || before.stage != crate::state::CombatStage::BlockersDeclared
            || !attacker_is_blocked(&before, *first)
            || !attacker_is_blocked(&before, *second)
        {
            return faulted(EngineFault::ProgramEvaluation);
        }
        let first_blockers = blockers_for(&before, *first);
        let second_blockers = blockers_for(&before, *second);
        if !second_blockers
            .iter()
            .all(|blocker| self.can_take_blocks(&before, *blocker, &[*first]))
            || !first_blockers
                .iter()
                .all(|blocker| self.can_take_blocks(&before, *blocker, &[*second]))
        {
            return self.finish_blocks_between_attackers_ability(
                meta,
                stack_object,
                ability,
                vec![start_resolving(self, stack_object)],
            );
        }
        let mut after = before.clone();
        for assignment in &mut after.blockers {
            let has_first = assignment.attackers.contains(first);
            let has_second = assignment.attackers.contains(second);
            if has_first == has_second {
                continue;
            }
            let from = if has_first { *first } else { *second };
            let to = if has_first { *second } else { *first };
            for attacker in &mut assignment.attackers {
                if *attacker == from {
                    *attacker = to;
                }
            }
        }
        let mutations = match self.block_exchange_mutations(stack_object, before, after, &[]) {
            Ok(mutations) => mutations,
            Err(error) => return faulted(error),
        };
        self.finish_blocks_between_attackers_ability(meta, stack_object, ability, mutations)
    }

    fn resolve_blocks_between_blockers(
        &mut self,
        meta: MagicCommandMeta,
        stack_object: ObjectId,
        ability: &StackAbilityState,
        first: ObjectId,
        second: ObjectId,
    ) -> MagicOutcome {
        let Some(before) = self.active_flow().combat.clone() else {
            return faulted(EngineFault::CombatMissing);
        };
        if first == second {
            return faulted(EngineFault::ProgramEvaluation);
        }
        let Some(first_assignment) = before
            .blockers
            .iter()
            .find(|assignment| assignment.blocker == first)
        else {
            return self.finish_blocks_between_attackers_ability(
                meta,
                stack_object,
                ability,
                vec![start_resolving(self, stack_object)],
            );
        };
        let Some(second_assignment) = before
            .blockers
            .iter()
            .find(|assignment| assignment.blocker == second)
        else {
            return self.finish_blocks_between_attackers_ability(
                meta,
                stack_object,
                ability,
                vec![start_resolving(self, stack_object)],
            );
        };
        if first_assignment.controller != second_assignment.controller
            || first_assignment.controller == ability.controller
            || !self.can_take_blocks(&before, first, &second_assignment.attackers)
            || !self.can_take_blocks(&before, second, &first_assignment.attackers)
        {
            return self.finish_blocks_between_attackers_ability(
                meta,
                stack_object,
                ability,
                vec![start_resolving(self, stack_object)],
            );
        }
        let mut after = before.clone();
        let mut first_assignment = first_assignment.clone();
        let mut second_assignment = second_assignment.clone();
        std::mem::swap(
            &mut first_assignment.attackers,
            &mut second_assignment.attackers,
        );
        remove_from_combat(&mut after, first);
        remove_from_combat(&mut after, second);
        after.blockers.extend(
            [first_assignment, second_assignment]
                .into_iter()
                .filter(|assignment| !assignment.attackers.is_empty()),
        );
        let mutations =
            match self.block_exchange_mutations(stack_object, before, after, &[first, second]) {
                Ok(mutations) => mutations,
                Err(error) => return faulted(error),
            };
        self.finish_blocks_between_attackers_ability(meta, stack_object, ability, mutations)
    }

    fn block_exchange_mutations(
        &self,
        stack_object: ObjectId,
        before: vizier_core::Shared<CombatState>,
        mut after: vizier_core::Shared<CombatState>,
        removed: &[ObjectId],
    ) -> Result<Vec<MagicEventKind>, EngineFault> {
        let mut mutations = vec![start_resolving(self, stack_object)];
        if before == after && removed.is_empty() {
            return Ok(mutations);
        }
        let caused_by = self
            .state
            .next_event
            .0
            .checked_add(1)
            .map(EventSeq)
            .ok_or(EngineFault::ProgramEvaluation)?;
        for assignment in &mut after.blockers {
            if removed.contains(&assignment.blocker) {
                assignment.origin = BlockOrigin::EffectMadeBlocking;
                assignment.declared_at = caused_by;
            }
        }
        after.record_blockers();

        let prior_blocks: BTreeMap<_, _> = before
            .blockers
            .iter()
            .map(|assignment| (assignment.blocker, assignment.attackers.as_slice()))
            .collect();
        let mut observed = Vec::new();
        for assignment in &after.blockers {
            let blocker = assignment.blocker;
            // A creature removed and put back into combat starts blocking again.
            // An attacker remains blocked even when all its blockers are removed.
            let starts_blocking = removed.contains(&blocker);
            if starts_blocking {
                observed.extend(super::delayed_destruction::becomes_blocking_triggers(
                    self, &after, blocker, caused_by,
                )?);
            }
            let prior = prior_blocks.get(&blocker).copied().unwrap_or_default();
            for &attacker in &assignment.attackers {
                if starts_blocking || !prior.contains(&attacker) {
                    observed.extend(super::delayed_destruction::combat_block_pair_triggers(
                        self, blocker, attacker, caused_by, &after,
                    )?);
                }
            }
        }
        let restarted = after
            .blockers
            .iter()
            .map(|assignment| assignment.blocker)
            .filter(|blocker| removed.contains(blocker))
            .collect::<Vec<_>>();
        super::described_subjects::observe_blocks(
            self,
            &after,
            &restarted,
            caused_by,
            &mut observed,
        )?;
        super::trigger_rule::apply_uncaused(self.rules_query(), &mut observed, 0)?;
        self.retain_declaration_triggers(&mut observed)?;
        let history = super::combat_opponents::record(self, &after)?;
        mutations.push(MagicEventKind::CombatChanged {
            game: self.state.active_game_id(),
            flow: self.active_flow_id(),
            before: Some(before),
            after: Some(after),
        });
        mutations.extend(history);
        mutations.extend(super::triggers::enqueue_triggers(&self.state, observed)?);
        Ok(mutations)
    }

    fn can_take_blocks(
        &self,
        combat: &crate::state::CombatState,
        blocker: ObjectId,
        attackers: &[ObjectId],
    ) -> bool {
        let oracle = self.block_oracle();
        let mut bands = BTreeSet::new();
        let mut selections = 0;
        for attacker in attackers {
            let Some(assignment) = combat
                .attackers
                .iter()
                .find(|entry| entry.attacker == *attacker)
            else {
                return false;
            };
            if !self.can_block(blocker, assignment.defending_player)
                || !oracle.can_block(blocker, *attacker)
            {
                return false;
            }
            // Declaring one block against an attacking band blocks the whole band.
            if assignment.band.is_none_or(|band| bands.insert(band)) {
                selections += 1;
            }
        }
        selections <= self.block_capacity(blocker)
    }

    fn finish_blocks_between_attackers_ability(
        &mut self,
        meta: MagicCommandMeta,
        stack_object: ObjectId,
        ability: &StackAbilityState,
        mutations: Vec<MagicEventKind>,
    ) -> MagicOutcome {
        self.commit_with_state_based_plan(
            meta,
            RulesSource::Object(ability.source.clone()),
            BoundaryPlan {
                lifelink: None,
                reveal_grants: Vec::new(),
                payment_prefix: Vec::new(),
                before: mutations,
                before_zone_change_batches: Vec::new(),
                middle: Vec::new(),
                middle_zone_change_batches: Vec::new(),
                post_middle: Vec::new(),
                conditional_zone_moves: Vec::new(),
                library_edits: Vec::new(),
                ordered_draws: Vec::new(),
                draws: Vec::new(),
                random_discards: Vec::new(),
                zone_change_batches: vec![vec![ZoneChangeRequest::retire(stack_object)]],
                post_zone_change_library_edits: Vec::new(),
                after: vec![stop_resolving(self, stack_object)],
                mana_activations: Vec::new(),
            },
            self.priority_starter(),
        )
    }

    pub(super) fn resolve_combat_reassignment(
        &mut self,
        meta: MagicCommandMeta,
        spell_object: ObjectId,
        target: &TargetRef,
    ) -> MagicOutcome {
        let TargetRef::Object(expected_target) = target else {
            return faulted(EngineFault::ProgramEvaluation);
        };
        let Some(context) = self.combat_reassignment_context(spell_object) else {
            return faulted(EngineFault::ProgramEvaluation);
        };
        if context.target != *expected_target {
            return faulted(EngineFault::ProgramEvaluation);
        }
        if context.candidates.is_empty() {
            return self.finish_combat_reassignment(meta, spell_object, &context, None);
        }
        let decision_player = self
            .state
            .objects()
            .get(spell_object)
            .and_then(|object| match &object.role {
                ObjectRole::Spell(spell) => Some(spell.controller),
                _ => None,
            })
            .expect("validated reassignment spell");
        self.suspend_spell_resolution_for_object_choice(
            meta,
            spell_object,
            decision_player,
            context.candidates,
        )
    }

    pub(super) fn current_combat_reassignment_candidates(
        &self,
        spell_object: ObjectId,
    ) -> Option<Vec<ObjectId>> {
        Some(self.combat_reassignment_context(spell_object)?.candidates)
    }

    pub(super) fn finish_suspended_combat_reassignment(
        &mut self,
        meta: MagicCommandMeta,
        spell_object: ObjectId,
        chosen_attacker: Option<ObjectId>,
    ) -> MagicOutcome {
        let Some(context) = self.combat_reassignment_context(spell_object) else {
            return faulted(EngineFault::ProgramEvaluation);
        };
        if chosen_attacker.is_some_and(|attacker| !context.candidates.contains(&attacker)) {
            return faulted(EngineFault::ProgramEvaluation);
        }
        self.finish_combat_reassignment(meta, spell_object, &context, chosen_attacker)
    }

    fn combat_reassignment_context(&self, spell_object: ObjectId) -> Option<ReassignmentContext> {
        let object = self.state.objects().get(spell_object)?;
        let ObjectRole::Spell(spell) = &object.role else {
            return None;
        };
        let program = self.pack.catalog().program(spell.program)?;
        if !program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ReassignCombatBlocks,
                    ..
                }
            )
        }) {
            return None;
        }
        let ability = self.spell_ability(spell_object)?;
        let target = match spell.choices.targets().next()? {
            TargetRef::Object(target) => *target,
            TargetRef::Player(_) | TargetRef::Team(_) => return None,
        };
        if ability.targets.as_slice().first()?.predicate != TargetPredicate::DefendingPlayerCreature
            || !super::query::target_matches(
                self,
                &ability.targets[0].predicate,
                spell.controller,
                &ObjectReference::Live(spell_object),
                Some(&spell.choices.variables),
                &TargetRef::Object(target),
            )
        {
            return None;
        }
        let target_controller = self.controller(target)?;
        let combat = self.active_flow().combat.as_ref()?;
        let candidates = combat
            .attackers
            .iter()
            .filter(|attacker| {
                attacker.current_defender.is_some()
                    && attacker.defending_player == target_controller
            })
            .map(|attacker| attacker.attacker)
            .collect::<Vec<_>>();
        Some(ReassignmentContext {
            target,
            target_controller,
            candidates,
        })
    }

    fn finish_combat_reassignment(
        &mut self,
        meta: MagicCommandMeta,
        spell_object: ObjectId,
        context: &ReassignmentContext,
        chosen_attacker: Option<ObjectId>,
    ) -> MagicOutcome {
        let Some(before) = self.active_flow().combat.clone() else {
            return faulted(EngineFault::CombatMissing);
        };
        let mut after = before.clone();
        let formerly_blocked = after
            .blockers
            .iter()
            .filter(|blocker| blocker.blocker == context.target)
            .flat_map(|blocker| blocker.attackers.iter().copied())
            .collect::<Vec<_>>();
        after
            .blockers
            .retain(|blocker| blocker.blocker != context.target);
        for attacker in &mut after.attackers {
            if formerly_blocked.contains(&attacker.attacker)
                && attacker.blockers_seen.len() == 1
                && attacker
                    .blockers_seen
                    .contains(&ObjectReference::Live(context.target))
            {
                attacker.block_status = BlockStatus::Unblocked;
            }
        }
        let Some(caused_by) = self.state.next_event.0.checked_add(1).map(EventSeq) else {
            return faulted(EngineFault::ProgramEvaluation);
        };
        let mut new_pairs = Vec::new();
        if let Some(attacker) = chosen_attacker {
            let attackers = super::combat::band_members(&after, attacker);
            for assignment in &mut after.attackers {
                if attackers.contains(&assignment.attacker)
                    && matches!(assignment.block_status, BlockStatus::Unblocked)
                {
                    assignment.block_status = BlockStatus::BecameBlocked { event: caused_by };
                }
            }
            new_pairs.extend(attackers.iter().copied());
            super::ninjutsu::join_second_damage_step(&mut after, context.target);
            after.blockers.push(BlockerAssignment {
                blocker: context.target,
                controller: context.target_controller,
                attackers,
                origin: BlockOrigin::EffectMadeBlocking,
                declared_at: caused_by,
            });
        }
        after.record_blockers();
        let mut mutations = vec![start_resolving(self, spell_object)];
        if before != after {
            mutations.push(MagicEventKind::CombatChanged {
                game: self.state.active_game_id(),
                flow: self.active_flow_id(),
                before: Some(before),
                after: Some(after.clone()),
            });
            match super::combat_opponents::record(self, &after) {
                Ok(events) => mutations.extend(events),
                Err(error) => return faulted(error),
            }
        }
        let mut observed = Vec::new();
        let started = if new_pairs.is_empty() {
            &[][..]
        } else {
            std::slice::from_ref(&context.target)
        };
        if let Err(error) = super::described_subjects::observe_blocks(
            self,
            &after,
            started,
            caused_by,
            &mut observed,
        ) {
            return faulted(error);
        }
        if !new_pairs.is_empty() {
            match super::delayed_destruction::becomes_blocking_triggers(
                self,
                &after,
                context.target,
                caused_by,
            ) {
                Ok(triggers) => observed.extend(triggers),
                Err(error) => return faulted(error),
            }
        }
        for attacker in new_pairs {
            match super::delayed_destruction::becomes_blocked_triggers(
                self, &after, attacker, caused_by,
            ) {
                Ok(mut triggers) => observed.append(&mut triggers),
                Err(error) => return faulted(error),
            }
            match super::delayed_destruction::combat_block_pair_triggers(
                self,
                context.target,
                attacker,
                caused_by,
                &after,
            ) {
                Ok(mut triggers) => observed.append(&mut triggers),
                Err(error) => return faulted(error),
            }
        }
        if let Err(error) =
            super::trigger_rule::apply_uncaused(self.rules_query(), &mut observed, 0)
        {
            return faulted(error);
        }
        if let Err(error) = self.retain_declaration_triggers(&mut observed) {
            return faulted(error);
        }
        match super::triggers::enqueue_triggers(&self.state, observed) {
            Ok(mut triggers) => mutations.append(&mut triggers),
            Err(error) => return faulted(error),
        }
        self.finish_instant(
            meta,
            spell_object,
            InstantResolutionEffects {
                mutations,
                ..InstantResolutionEffects::default()
            },
        )
    }
}

fn attacker_is_blocked(combat: &crate::state::CombatState, attacker: ObjectId) -> bool {
    combat.attackers.iter().any(|entry| {
        entry.attacker == attacker
            && matches!(entry.block_status, BlockStatus::BecameBlocked { .. })
    })
}

fn blockers_for(combat: &crate::state::CombatState, attacker: ObjectId) -> Vec<ObjectId> {
    combat
        .blockers
        .iter()
        .filter(|entry| entry.attackers.contains(&attacker))
        .map(|entry| entry.blocker)
        .collect()
}
