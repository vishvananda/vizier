use super::command::{faulted, rejected};
use super::prevention::{DamageOrderChoice, DamageResolution};
use super::query::RulesQuery;
use super::resolve::SpellResolutionPlan;
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingDamageInterceptionOption, PendingDamageOrderDecision,
};
use crate::state::{
    CauseRef, DamageEvent, DamageRecipient, DamageSourceAssignment, MagicEventKind,
    ObjectReference, ObjectRole, RulesSource,
};

pub(super) fn plan_damage(
    engine: &MagicEngine,
    target: &crate::state::TargetRef,
    amount: i64,
    plan: &mut super::resolve::SpellResolutionPlan,
) -> Result<(), EngineFault> {
    if let Some(recipient) = engine.damage_recipient(target, amount)? {
        plan.recipients.push(recipient);
    }
    Ok(())
}

impl MagicEngine {
    pub(super) fn plan_spell_damage(
        &self,
        spell: vizier_core::ObjectId,
        recipients: Vec<DamageRecipient>,
        assignments: Vec<DamageSourceAssignment>,
    ) -> Result<DamageResolution, EngineFault> {
        self.plan_spell_damage_in(self.rules_query(), spell, recipients, assignments)
    }

    fn plan_spell_damage_in(
        &self,
        query: RulesQuery<'_>,
        spell: vizier_core::ObjectId,
        recipients: Vec<DamageRecipient>,
        mut assignments: Vec<DamageSourceAssignment>,
    ) -> Result<DamageResolution, EngineFault> {
        if !recipients.is_empty() {
            assignments.push(DamageSourceAssignment {
                source: ObjectReference::Live(spell),
                combat: false,
                deathtouch: false,
                infect: None,
                recipients,
                exceptions: crate::state::DamageExceptions::default(),
            });
        }
        self.damage_after_prevention_in(
            query,
            DamageEvent {
                results: Vec::new(),
                assignments,
                prevention: Vec::new(),
            },
        )
    }

    pub(super) fn resolve_planned_spell_damage(
        &mut self,
        meta: MagicCommandMeta,
        spell: vizier_core::ObjectId,
        recipients: Vec<DamageRecipient>,
        assignments: Vec<DamageSourceAssignment>,
        mutations: &mut Vec<MagicEventKind>,
    ) -> Option<MagicOutcome> {
        let resolution = (!recipients.is_empty() || !assignments.is_empty())
            .then(|| self.plan_spell_damage(spell, recipients, assignments));
        self.finish_planned_spell_damage(meta, spell, resolution, mutations)
    }

    pub(super) fn resolve_damage_after_spell_effects(
        &mut self,
        meta: MagicCommandMeta,
        spell: vizier_core::ObjectId,
        plan: &mut SpellResolutionPlan,
    ) -> Option<MagicOutcome> {
        let recipients = std::mem::take(&mut plan.recipients);
        let mut assignments = std::mem::take(&mut plan.source_assignments);
        let fight = plan.fight_after_modifier.take();
        let from_each = std::mem::take(&mut plan.from_each_after_modifier);
        if fight.is_none() && from_each.is_empty() {
            return self.resolve_planned_spell_damage(
                meta,
                spell,
                recipients,
                assignments,
                &mut plan.mutations,
            );
        }
        // Fight and damage from each source read the changed power and prevention eligibility from the
        // same reducer-staged prefix. The accepted command commits it once.
        let resolution = self.rules_query().with_staged_changes(
            &RulesSource::Object(ObjectReference::Live(spell)),
            CauseRef::Command(meta.command_id),
            &plan.mutations,
            |query| {
                if let Some((first, second)) = &fight {
                    assignments.extend(super::fight::assignments(query, first, second)?);
                }
                for proposal in &from_each {
                    query.plan_damage_from_each(proposal, &mut assignments)?;
                }
                self.plan_spell_damage_in(query, spell, recipients, assignments)
            },
        );
        self.finish_planned_spell_damage(meta, spell, Some(resolution), &mut plan.mutations)
    }

    fn finish_planned_spell_damage(
        &mut self,
        meta: MagicCommandMeta,
        spell: vizier_core::ObjectId,
        resolution: Option<Result<DamageResolution, EngineFault>>,
        output: &mut Vec<MagicEventKind>,
    ) -> Option<MagicOutcome> {
        if let Some(resolution) = resolution {
            match resolution {
                Ok(DamageResolution::Complete {
                    damage,
                    mut mutations,
                }) => {
                    output.append(&mut mutations);
                    if let Some(damage) = damage {
                        output.push(MagicEventKind::DamageDealt(damage));
                    }
                }
                Ok(DamageResolution::Choice(choice)) => {
                    return Some(self.suspend_damage_order(
                        meta,
                        super::in_flight::InFlightSubject::ResolutionSpell(spell),
                        &choice,
                    ));
                }
                Err(error) => return Some(faulted(error)),
            }
        }
        if matches!(
            self.in_flight.as_ref().map(|in_flight| &in_flight.stage),
            Some(super::in_flight::InFlightStage::DamageOrder { .. })
        ) {
            self.in_flight = None;
        }
        None
    }

    pub(super) fn suspend_damage_order(
        &mut self,
        meta: MagicCommandMeta,
        subject: super::in_flight::InFlightSubject,
        choice: &DamageOrderChoice,
    ) -> MagicOutcome {
        let in_flight = match self.in_flight.take() {
            Some(mut value) => {
                if value.subject != subject
                    || value
                        .continue_damage_order(
                            choice.player,
                            choice.proposal.clone(),
                            choice.choices.clone(),
                            choice.affected,
                            choice.options.clone(),
                        )
                        .is_err()
                {
                    self.in_flight = Some(value);
                    return faulted(EngineFault::InvalidInFlightCursor);
                }
                value
            }
            None => match super::in_flight::InFlightAction::for_damage_order(
                &self.state,
                meta,
                subject,
                choice,
            ) {
                Ok(value) => value,
                Err(error) => return faulted(error),
            },
        };
        self.in_flight = Some(in_flight);
        self.pending_damage_order().map_or_else(
            || faulted(EngineFault::DecisionRouting),
            MagicOutcome::SuspendedDamageOrder,
        )
    }

    pub(super) fn pending_damage_order(&self) -> Option<PendingDamageOrderDecision> {
        let cursor = self.in_flight.as_ref()?;
        let super::in_flight::InFlightStage::DamageOrder { options, .. } = &cursor.stage else {
            return None;
        };
        Some(PendingDamageOrderDecision {
            id: cursor.decision,
            player: cursor.decision_player,
            authority: self.decision_authority(cursor.decision_player)?,
            expected_revision: cursor.decision_revision,
            options: options
                .iter()
                .map(|option| PendingDamageInterceptionOption {
                    id: option.id,
                    kind: option.kind,
                    source: option.source,
                    share: option.share(),
                })
                .collect(),
        })
    }

    pub(super) fn resume_damage_order(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> MagicOutcome {
        let MagicCommand::ChooseDamageInterception {
            decision_id,
            decision_revision,
            option,
        } = command
        else {
            return faulted(EngineFault::DecisionRouting);
        };
        let (key, stored) = match self.stored_resume(meta, &command) {
            Ok(found) => found,
            Err(outcome) => return *outcome,
        };
        let stored = stored.clone();
        if let Err(code) = self.validate_meta(meta) {
            return rejected(code);
        }
        let Some(in_flight) = self.in_flight.as_ref() else {
            return rejected(CommandRejection::NoPendingDecision);
        };
        let super::in_flight::InFlightStage::DamageOrder { options, .. } = &in_flight.stage else {
            return rejected(CommandRejection::IllegalDamageInterceptionDecision);
        };
        let selected = options
            .iter()
            .find(|candidate| candidate.id == option)
            .map(|candidate| candidate.interception);
        if !in_flight.matches_resume_meta(meta)
            || in_flight.decision_player != meta.player
            || in_flight.decision != decision_id
            || in_flight.decision_revision != decision_revision
            || in_flight.validate_fence_in(self).is_err()
            || (in_flight.evaluation.is_some() && self.validate_in_flight().is_err())
            || selected.is_none()
        {
            return rejected(CommandRejection::IllegalDamageInterceptionDecision);
        }
        let subject = in_flight.subject;
        if self
            .in_flight
            .as_mut()
            .expect("validated damage decision")
            .select_damage_interception(selected.expect("checked option"))
            .is_err()
        {
            return faulted(EngineFault::InvalidInFlightCursor);
        }
        let suspended = self.in_flight.clone();
        let evaluated = self
            .in_flight
            .as_ref()
            .is_some_and(|cursor| cursor.evaluation.is_some());
        let outcome = if self
            .in_flight
            .as_ref()
            .is_some_and(|cursor| cursor.boundary_damage.is_some())
        {
            super::mana_damage::resume(self, stored.meta, &stored.command)
        } else if evaluated {
            super::resolution_evaluation::resume_damage(self, stored.meta)
                .unwrap_or_else(|| faulted(EngineFault::InvalidInFlightCursor))
        } else {
            match subject {
                super::in_flight::InFlightSubject::ResolutionSpell(object) => {
                    let Some(ObjectRole::Spell(spell)) = self
                        .state
                        .objects()
                        .get(object)
                        .map(|object| object.role.clone())
                    else {
                        return faulted(EngineFault::StackObject);
                    };
                    self.resolve_spell(meta, object, &spell)
                }
                super::in_flight::InFlightSubject::ResolutionAbility(object) => {
                    let Some(ObjectRole::StackAbility(ability)) = self
                        .state
                        .objects()
                        .get(object)
                        .map(|object| object.role.clone())
                    else {
                        return faulted(EngineFault::StackObject);
                    };
                    self.resolve_stack_ability(meta, object, &ability)
                }
                super::in_flight::InFlightSubject::CombatDamage => {
                    if self.active_flow().turn.step
                        == Some(crate::state::StepKind::FirstStrikeCombatDamage)
                    {
                        self.regular_combat_damage(meta)
                    } else {
                        self.combat_damage(meta)
                    }
                }
                super::in_flight::InFlightSubject::CombatDamageAssignment => {
                    match &stored.command {
                        // The assignment is the attacking player's, so it
                        // runs again as theirs. Run as the answer's, when the
                        // defender chose how their damage was prevented, it
                        // looked for the defender's damage to assign, found
                        // none and was refused, and the choice could never be
                        // answered.
                        MagicCommand::AssignCombatDamage { assignments } => {
                            self.assign_combat_damage(stored.meta, assignments)
                        }
                        _ => faulted(EngineFault::InvalidInFlightCursor),
                    }
                }
                super::in_flight::InFlightSubject::Cast(_)
                | super::in_flight::InFlightSubject::CastBack(_)
                | super::in_flight::InFlightSubject::ActivatedAbility(_)
                | super::in_flight::InFlightSubject::SpecialAction(_)
                | super::in_flight::InFlightSubject::PlayLand(_)
                | super::in_flight::InFlightSubject::TurnUntap(_)
                | super::in_flight::InFlightSubject::CombatDeclaration
                | super::in_flight::InFlightSubject::TriggerPlacement(_)
                | super::in_flight::InFlightSubject::ReturnEntry(_)
                | super::in_flight::InFlightSubject::TurnBoundary
                | super::in_flight::InFlightSubject::OpeningHand => {
                    faulted(EngineFault::InvalidInFlightCursor)
                }
            }
        };
        if !matches!(
            outcome,
            MagicOutcome::Committed(_)
                | MagicOutcome::SuspendedDamageOrder(_)
                | MagicOutcome::SuspendedPayment(_)
                | MagicOutcome::SuspendedValueChoice(_)
                | MagicOutcome::WorkYield(_)
                | MagicOutcome::SuspendedReplacement(_)
                | MagicOutcome::SuspendedObjectGroup(_)
                | MagicOutcome::SuspendedObjectChoice(_)
                | MagicOutcome::SuspendedComponent(_)
                | MagicOutcome::SuspendedDiscardPlacement(_)
                | MagicOutcome::SuspendedModes(_)
        ) {
            self.in_flight = suspended;
        }
        self.record_resumed_outcome(key, meta, command, outcome)
    }
}
