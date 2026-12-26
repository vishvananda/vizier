use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Capability, Operation, Program};

use super::command::{BoundaryPlan, faulted, rejected};
use super::evaluator::{ProgramEffect, evaluate_verified};
use super::query::AbilityTargetQueries;
use super::resolve::{
    InstantResolutionEffects, spell_program_inputs, start_resolving, stop_resolving,
};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingTapStateDecision,
};
use crate::state::{ObjectReference, ObjectRole, TargetRef};

/// "You may tap or untap" as the only effect of its program. The command
/// owner asks for it, also for a mode (rule 700.2): the instruction cursor
/// has no such question. One visit of each operation.
pub(super) fn sole_effect(operations: &[Operation]) -> bool {
    operations.iter().all(|operation| {
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            return sole_effect(then_operations) && sole_effect(else_operations);
        }
        matches!(
            operation,
            Operation::Return
                | Operation::ApplyAction {
                    kind: ActionKind::ChooseTappedState,
                    ..
                }
        ) || vizier_rules::choice_prefix::read_only(operation)
    })
}

/// Whether the program asks for a tap or untap and does nothing else.
pub(super) fn is_only_question(program: &Program) -> bool {
    program
        .required_capabilities
        .contains(&Capability::CoreAction(ActionKind::ChooseTappedState))
        && sole_effect(&program.operations)
}

impl MagicEngine {
    pub(super) fn suspend_resolution_for_tap_state_choice(
        &mut self,
        meta: MagicCommandMeta,
        stack_object: ObjectId,
        decision_player: PlayerId,
        target: ObjectId,
    ) -> MagicOutcome {
        let subject = match self
            .rules_query()
            .resolution_object(stack_object)
            .map(|object| &object.role)
        {
            Some(crate::state::ObjectRole::StackAbility(_)) => {
                super::in_flight::InFlightSubject::ResolutionAbility(stack_object)
            }
            Some(crate::state::ObjectRole::Spell(_)) => {
                super::in_flight::InFlightSubject::ResolutionSpell(stack_object)
            }
            _ => return faulted(EngineFault::StackObject),
        };
        let in_flight = match super::in_flight::InFlightAction::for_resolution_tap_state_choice(
            &self.state,
            meta,
            subject,
            decision_player,
            target,
        ) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        let pending = PendingTapStateDecision {
            id: in_flight.decision,
            player: decision_player,
            authority: self
                .decision_authority(decision_player)
                .expect("validated decision subject"),
            source: stack_object,
            target,
            expected_revision: in_flight.decision_revision,
        };
        self.in_flight = Some(in_flight);
        MagicOutcome::SuspendedTapState(pending)
    }

    pub(super) fn resume_tap_state_choice(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> MagicOutcome {
        let (decision_id, decision_revision, tapped) = match &command {
            MagicCommand::ChooseTappedState {
                decision_id,
                decision_revision,
                tapped,
            } => (*decision_id, *decision_revision, Some(*tapped)),
            MagicCommand::DecisionCancellation {
                decision_id,
                decision_revision,
            } => (*decision_id, *decision_revision, None),
            _ => return faulted(EngineFault::DecisionRouting),
        };
        let (key, _) = match self.stored_resume(meta, &command) {
            Ok(found) => found,
            Err(outcome) => return *outcome,
        };
        if let Err(code) = self.validate_meta(meta) {
            return rejected(code);
        }
        let Some(in_flight) = self.in_flight.as_ref() else {
            return rejected(CommandRejection::NoPendingDecision);
        };
        let super::in_flight::InFlightStage::TapStateChoice {
            target,
            ref optional_untap,
        } = in_flight.stage
        else {
            return rejected(CommandRejection::IllegalObjectDecision);
        };
        let optional_untap = optional_untap.clone();
        let is_optional_untap = optional_untap.is_some();
        let context_matches = optional_untap.as_ref().map_or_else(
            || {
                self.current_tap_state_choice(in_flight.subject.object())
                    == Some((in_flight.decision_player, target))
            },
            |progress| {
                tapped.is_some()
                    && self.current_optional_untap_choice(target, progress)
                        == Some(in_flight.decision_player)
            },
        );
        if !in_flight.matches_resume_meta(meta)
            || in_flight.decision_player != meta.player
            || in_flight.decision != decision_id
            || in_flight.decision_revision != decision_revision
            || in_flight.validate_fence_in(self).is_err()
            || !context_matches
        {
            return rejected(CommandRejection::IllegalObjectDecision);
        }
        let suspended = self.in_flight.take().expect("validated tap-state cursor");
        let original = suspended.clone();
        let outcome = if let Some(progress) = optional_untap {
            self.finish_optional_untap_choice(
                suspended.meta,
                target,
                progress,
                tapped.expect("optional untap requires a state"),
                suspended,
            )
        } else {
            let stack_object = suspended.subject.object();
            match suspended.subject {
                super::in_flight::InFlightSubject::ResolutionSpell(_) => {
                    let mut effects = InstantResolutionEffects::default();
                    effects.mutations.push(start_resolving(self, stack_object));
                    if let Some(tapped) = tapped {
                        let actor = self.rules_query().controller(stack_object);
                        match self.set_tapped_mutation(&TargetRef::Object(target), tapped, actor) {
                            Ok(Some(mutation)) => effects.mutations.push(mutation),
                            Ok(None) => {}
                            Err(error) => {
                                self.in_flight = Some(original);
                                return faulted(error);
                            }
                        }
                    }
                    self.finish_instant(meta, stack_object, effects)
                }
                super::in_flight::InFlightSubject::ResolutionAbility(_) => self
                    .finish_resolution_ability_tap_state_choice(meta, stack_object, target, tapped),
                _ => faulted(EngineFault::InvalidInFlightCursor),
            }
        };
        if !(outcome.accepted_boundary()
            || is_optional_untap && matches!(outcome, MagicOutcome::SuspendedTapState(_)))
        {
            self.in_flight = Some(original);
        }
        self.record_resumed_outcome(key, meta, command, outcome)
    }

    pub(super) fn current_tap_state_choice(
        &self,
        stack_object: ObjectId,
    ) -> Option<(PlayerId, ObjectId)> {
        let object = self.rules_query().resolution_object(stack_object)?;
        let (controller, effects) = match &object.role {
            ObjectRole::Spell(spell) => {
                let ability = self.spell_ability(stack_object)?;
                let (program, verification) = self.pack.verified_program(spell.program)?;
                let parameters =
                    spell_program_inputs(program, ability, &spell.choices, spell.controller)?;
                let queries = AbilityTargetQueries {
                    observation: crate::game::query::TargetObservation::default(),
                    query: self.rules_query(),
                    ability: ability.id,
                    groups: &ability.targets,
                    choices: &spell.choices,
                    source_controller: spell.controller,
                    source: ObjectReference::Live(stack_object),
                    variables: Some(&spell.choices.variables),
                };
                (
                    spell.controller,
                    evaluate_verified(
                        &queries,
                        self.pack.ruleset(),
                        program,
                        verification,
                        parameters,
                    )
                    .ok()?,
                )
            }
            ObjectRole::StackAbility(_) => {
                let ability = self.rules_query().resolution_ability(stack_object)?;
                let definition = self.pack.catalog().ability(ability.definition)?;
                (
                    ability.controller,
                    super::triggers::conditional_stack_effects(
                        self.rules_query(),
                        &ability,
                        definition,
                        true,
                        None,
                        &ability.choices,
                    )
                    .ok()?,
                )
            }
            _ => return None,
        };
        let [
            ProgramEffect::ChooseTappedState {
                target: TargetRef::Object(target),
            },
        ] = effects.as_slice()
        else {
            return None;
        };
        Some((controller, *target))
    }

    fn finish_resolution_ability_tap_state_choice(
        &mut self,
        meta: MagicCommandMeta,
        stack_object: ObjectId,
        target: ObjectId,
        tapped: Option<bool>,
    ) -> MagicOutcome {
        let Some(ability) = self
            .rules_query()
            .resolution_ability(stack_object)
            .map(std::borrow::Cow::into_owned)
        else {
            return faulted(EngineFault::StackObject);
        };
        let mut mutations = Vec::new();
        if let Some(tapped) = tapped {
            let actor = Some(ability.controller);
            match self.set_tapped_mutation(&TargetRef::Object(target), tapped, actor) {
                Ok(Some(mutation)) => mutations.push(mutation),
                Ok(None) => {}
                Err(error) => return faulted(error),
            }
        }
        self.commit_with_state_based_plan(
            meta,
            crate::state::RulesSource::Object(ability.source),
            BoundaryPlan {
                lifelink: None,
                reveal_grants: Vec::new(),
                payment_prefix: Vec::new(),
                before: vec![start_resolving(self, stack_object)],
                before_zone_change_batches: Vec::new(),
                middle: mutations,
                middle_zone_change_batches: Vec::new(),
                post_middle: Vec::new(),
                conditional_zone_moves: Vec::new(),
                library_edits: Vec::new(),
                ordered_draws: Vec::new(),
                draws: Vec::new(),
                random_discards: Vec::new(),
                zone_change_batches: vec![vec![crate::state::ZoneChangeRequest::retire(
                    stack_object,
                )]],
                post_zone_change_library_edits: Vec::new(),
                after: vec![stop_resolving(self, stack_object)],
                mana_activations: Vec::new(),
            },
            self.priority_starter(),
        )
    }
}
