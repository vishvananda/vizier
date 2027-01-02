#[path = "resolve_instant_finish.rs"]
mod instant_finish;
use super::command::{BoundaryPlan, faulted, rejected};
use super::damage_order::plan_damage;
use super::draw::DrawInstruction;
use super::evaluator::{DestroySelection, ProgramEffect, RuntimeValue, evaluate_verified};
use super::query::{AbilityTargetQueries, target_matches};
use super::random_discard::RandomDiscardInstruction;
use super::zone_move::to_graveyard;
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
};
use crate::state::EvaluatedProposal;
use crate::state::{
    DamageRecipient, DamageSourceAssignment, EffectId, MagicEventKind, ObjectReference, ObjectRole,
    PriorityState, RulesSource, StackChoices, TargetRef, TurnMachineState, ZoneChangeRequest,
};
use vizier_core::{ObjectId, PlayerId, StateRevision};
use vizier_rules::ValueType;

#[path = "resolve_destruction.rs"]
mod destruction;
#[path = "resolve_flow.rs"]
mod flow;
#[path = "resolve_modal_multi.rs"]
mod modal_multi;
#[path = "resolve_plan_core.rs"]
mod plan_core;
#[path = "resolve_planning.rs"]
mod planning;
#[path = "resolve_priority.rs"]
mod priority;
#[cfg(test)]
#[path = "resolve_program_inputs_tests.rs"]
pub(crate) mod program_inputs_tests;
#[path = "resolve_schedule.rs"]
mod schedule_effects;
#[path = "resolve_staged_program.rs"]
mod staged_program;
#[path = "resolve_target_legality.rs"]
pub(in crate::game) mod target_legality;
#[path = "resolve_token.rs"]
mod token;
pub(super) use flow::InstantResolutionEffects;
use flow::push_draw;
pub(super) struct SpellResolutionPlan {
    pub(super) reveal_grants: Vec<Vec<MagicEventKind>>,
    pub(super) mutations: Vec<MagicEventKind>,
    pub(super) after: Vec<MagicEventKind>,
    pub(super) before_requests: Vec<Vec<ZoneChangeRequest>>,
    middle_mutations: Vec<MagicEventKind>,
    pub(super) conditional_zone_moves: Vec<super::command::ConditionalZoneMovePlan>,
    pub(super) library_edits: Vec<crate::state::LibraryEdit>,
    pub(super) draws: Vec<DrawInstruction>,
    random_discards: Vec<RandomDiscardInstruction>,
    pub(super) requests: Vec<ZoneChangeRequest>,
    pub(super) recipients: Vec<DamageRecipient>,
    pub(super) source_assignments: Vec<DamageSourceAssignment>,
    pub(super) fight_after_modifier: Option<(TargetRef, TargetRef)>,
    /// Damage from each source that an earlier effect of this resolution can
    /// change the power of.
    pub(super) from_each_after_modifier: Vec<super::damage::PowerDamageSources>,
    pub(super) effect_ids: std::vec::IntoIter<EffectId>,
    /// The planned effects of the objects that arrive in this resolution.
    arrivals: Vec<crate::state::EffectState>,
    turn_before: TurnMachineState,
    pub(super) turn_after: TurnMachineState,
}

#[derive(Default)]
pub(super) struct StagedSpellPrelude {
    pub(super) mutations: Vec<MagicEventKind>,
    pub(super) zone_change_batches: Vec<Vec<ZoneChangeRequest>>,
    pub(super) mana_change: Option<MagicEventKind>,
    pub(super) mana_activations: Vec<super::command::ManaActivationObservation>,
}

pub(super) struct DestructionPlan {
    pub(super) mutations: Vec<MagicEventKind>,
    pub(super) requests: Vec<ZoneChangeRequest>,
}

fn extend_destruction(plan: &mut SpellResolutionPlan, destruction: DestructionPlan) {
    plan.mutations.extend(destruction.mutations);
    plan.requests.extend(destruction.requests);
}

fn target_resume_command(
    command: &MagicCommand,
) -> Option<(
    vizier_core::DecisionId,
    StateRevision,
    Option<Vec<crate::TargetSelection>>,
)> {
    match command {
        MagicCommand::ChooseTargets {
            decision_id,
            decision_revision,
            groups,
        } => Some((*decision_id, *decision_revision, Some(groups.clone()))),
        MagicCommand::DecisionCancellation {
            decision_id,
            decision_revision,
        } => Some((*decision_id, *decision_revision, None)),
        _ => None,
    }
}

struct PendingTriggerTargetResume {
    subject: super::in_flight::InFlightSubject,
    origin_meta: MagicCommandMeta,
    origin_player: PlayerId,
    decision_player: PlayerId,
    groups: Vec<super::PendingTargetGroup>,
    announced_choices: StackChoices,
    selections: Option<Vec<crate::TargetSelection>>,
}

fn resume_target_groups(
    engine: &MagicEngine,
    in_flight: &super::in_flight::InFlightAction,
    origin_player: PlayerId,
    copy_target_context: Option<&(Vec<super::PendingTargetGroup>, StackChoices)>,
    reassignment_target_context: Option<&(Vec<super::PendingTargetGroup>, StackChoices)>,
) -> Vec<super::PendingTargetGroup> {
    let super::in_flight::InFlightStage::Targets {
        choices: announced_choices,
        ..
    } = &in_flight.stage
    else {
        return Vec::new();
    };
    let subject = in_flight.subject;
    copy_target_context
        .or(reassignment_target_context)
        .map_or_else(
            || {
                let all_groups =
                    engine.legal_target_groups_for_subject_with_choices(subject, announced_choices);
                let chooser = if in_flight.decision_player == origin_player {
                    vizier_content_magic::TargetChooser::AbilityController
                } else {
                    vizier_content_magic::TargetChooser::OpponentChosenByAbilityController
                };
                engine.target_groups_with_chooser(
                    subject,
                    announced_choices,
                    &all_groups,
                    chooser,
                    Some(in_flight.decision_player),
                )
            },
            |context| context.0.clone(),
        )
}

impl MagicEngine {
    pub(super) fn resume_target(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> MagicOutcome {
        let Some((decision_id, decision_revision, selections)) = target_resume_command(&command)
        else {
            return faulted(EngineFault::DecisionRouting);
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
        if !matches!(
            &in_flight.stage,
            super::in_flight::InFlightStage::Targets { .. }
        ) {
            return rejected(CommandRejection::IllegalTargetDecision);
        }
        if !in_flight.matches_resume_meta(meta)
            || in_flight.decision_player != meta.player
            || in_flight.decision != decision_id
            || decision_revision != in_flight.decision_revision
            || in_flight.validate_fence_in(self).is_err()
        {
            return rejected(CommandRejection::IllegalTargetDecision);
        }
        if let Some(outcome) = self.resume_evaluated_targets(meta, selections.as_deref()) {
            return self.record_resumed_outcome(key, meta, command, outcome);
        }
        let Some(in_flight) = self.in_flight.as_ref() else {
            return faulted(EngineFault::DecisionRouting);
        };
        let super::in_flight::InFlightStage::Targets {
            groups,
            choices: announced_choices,
        } = &in_flight.stage
        else {
            return faulted(EngineFault::DecisionRouting);
        };
        let subject = in_flight.subject;
        let trigger_target_context = self.is_pending_trigger_target(subject)
            || matches!(
                subject,
                super::in_flight::InFlightSubject::ResolutionAbility(_)
            ) && !announced_choices.modes.is_empty();
        let origin_player = if trigger_target_context {
            self.controller(subject.object())
                .unwrap_or(in_flight.meta.player)
        } else if let super::in_flight::InFlightSubject::Cast(object) = subject {
            super::cast_method::controller(self, object, in_flight.meta.player)
        } else {
            super::cascade::cast_controller(self, subject.object())
                .or_else(|| super::delayed_free_cast::casting_player(self, subject))
                .unwrap_or(in_flight.meta.player)
        };
        let origin_meta = if trigger_target_context {
            MagicCommandMeta {
                player: origin_player,
                ..in_flight.meta
            }
        } else {
            in_flight.meta
        };
        let copy_target_context = match subject {
            super::in_flight::InFlightSubject::ResolutionSpell(object)
            | super::in_flight::InFlightSubject::ResolutionAbility(object) => {
                super::copy_spell::current_target_context(self, object)
            }
            super::in_flight::InFlightSubject::Cast(_)
            | super::in_flight::InFlightSubject::CastBack(_)
            | super::in_flight::InFlightSubject::ActivatedAbility(_)
            | super::in_flight::InFlightSubject::SpecialAction(_)
            | super::in_flight::InFlightSubject::PlayLand(_)
            | super::in_flight::InFlightSubject::TurnUntap(_)
            | super::in_flight::InFlightSubject::TriggerPlacement(_)
            | super::in_flight::InFlightSubject::ReturnEntry(_)
            | super::in_flight::InFlightSubject::TurnBoundary
            | super::in_flight::InFlightSubject::OpeningHand
            | super::in_flight::InFlightSubject::CombatDamage
            | super::in_flight::InFlightSubject::CombatDamageAssignment
            | super::in_flight::InFlightSubject::CombatDeclaration => None,
        };
        let reassignment_target_context = if copy_target_context.is_none() {
            match subject {
                super::in_flight::InFlightSubject::ResolutionSpell(object)
                | super::in_flight::InFlightSubject::ResolutionAbility(object) => {
                    super::target_reassignment::current_target_context(self, object)
                }
                _ => None,
            }
        } else {
            None
        };
        let current_groups = resume_target_groups(
            self,
            in_flight,
            origin_player,
            copy_target_context.as_ref(),
            reassignment_target_context.as_ref(),
        );
        if !Self::target_groups_match(groups, &current_groups) {
            return rejected(CommandRejection::TargetContextChanged);
        }
        if copy_target_context.is_some() {
            return self.resume_copy_target(meta, &command, subject, &current_groups);
        }
        if reassignment_target_context.is_some() {
            return self.resume_target_reassignment(meta, &command, subject, &current_groups);
        }
        if trigger_target_context {
            let decision_player = in_flight.decision_player;
            return self.resume_pending_trigger_target(
                key,
                meta,
                command,
                PendingTriggerTargetResume {
                    subject,
                    origin_meta,
                    origin_player,
                    decision_player,
                    groups: groups.clone(),
                    announced_choices: announced_choices.clone(),
                    selections,
                },
            );
        }
        let Some(selections) = selections else {
            if in_flight.decision_player != origin_player
                || super::controlled_play::is_instructed_cast(self, subject)
            {
                return rejected(CommandRejection::IllegalTargetDecision);
            }
            let outcome = super::resolution_evaluation::exile_play::cancel_cast(self)
                .unwrap_or_else(|| {
                    self.in_flight = None;
                    MagicOutcome::DecisionAborted
                });
            let outcome = self.record_resumed_outcome(key, meta, command, outcome);
            return outcome;
        };
        let Some(target_choices) = super::target_selection::validate(groups, &selections) else {
            return rejected(CommandRejection::IllegalTargetDecision);
        };
        if !self
            .flagbearer_target_selection_is_legal(
                subject,
                origin_player,
                in_flight.decision_player,
                groups,
                &target_choices,
            )
            .unwrap_or(false)
        {
            return rejected(CommandRejection::IllegalTargetDecision);
        }
        let mut choices = announced_choices.clone();
        choices.target_groups.extend(target_choices.target_groups);
        choices.divisions.extend(target_choices.divisions);
        if in_flight.decision_player != origin_player {
            choices.set_target_chooser(Some(in_flight.decision_player));
        }
        let opponent_groups = self.target_groups_with_chooser(
            subject,
            &choices,
            &self.legal_target_groups_for_subject_with_choices(subject, &choices),
            vizier_content_magic::TargetChooser::OpponentChosenByAbilityController,
            None,
        );
        if in_flight.decision_player == origin_player && !opponent_groups.is_empty() {
            let outcome = self.suspend_for_opponent_target_groups(origin_meta, subject, choices);
            let outcome = self.record_resumed_outcome(key, meta, command, outcome);
            return outcome;
        }
        if self
            .validate_in_flight_choices(subject, origin_player, &choices)
            .is_err()
        {
            return rejected(CommandRejection::IllegalTargetDecision);
        }
        if self.requirements_for_subject(subject, &choices).is_none() {
            return faulted(EngineFault::AbilityDefinition);
        }
        // A cost can depend on the targets (rule 601.2f), which the price
        // reads from the payment stage, so the question is asked there.
        let announced = self.in_flight.clone();
        if let Err(code) = self
            .in_flight
            .as_mut()
            .expect("target transaction")
            .begin_payment_for_player(origin_player, choices.clone())
        {
            return faulted(code);
        }
        // Floating mana is spent only as the payer chooses, so only a cost
        // that takes no mana commits without asking.
        let free = self.subject_cost_is_free(origin_player, subject, &choices);
        let outcome = if free && !self.subject_requires_cost_choice(subject) {
            self.finish_paid_subject(origin_meta, origin_player, subject, &choices, &[])
        } else {
            self.in_flight = announced;
            self.suspend_subject_for_payment(origin_meta, subject, &choices)
        };
        self.record_resumed_outcome(key, meta, command, outcome)
    }

    fn resume_evaluated_targets(
        &mut self,
        meta: MagicCommandMeta,
        selections: Option<&[crate::TargetSelection]>,
    ) -> Option<MagicOutcome> {
        let in_flight = self.in_flight.as_ref()?;
        if super::resolution_evaluation::entry_integer_pending(self) {
            let cursor = in_flight.clone();
            return Some(
                super::resolution_evaluation::resume_entry_defender_selection(
                    self, &cursor, selections,
                ),
            );
        }
        if super::resolution_evaluation::region_card_move::selected_aura(in_flight).is_some() {
            let cursor = in_flight.clone();
            return Some(
                super::resolution_evaluation::region_card_move::resume_attachment(
                    self, &cursor, selections,
                ),
            );
        }
        super::resolution_evaluation::counter_distribution::resume_pending(self, meta, selections)
            .or_else(|| {
                super::resolution_evaluation::stack_copy::resume_pending(self, meta, selections)
            })
            .or_else(|| {
                super::resolution_evaluation::retarget::resume_pending(self, meta, selections)
            })
            .or_else(|| {
                super::resolution_evaluation::attacking_copy::resume_pending(self, meta, selections)
            })
    }

    fn resume_pending_trigger_target(
        &mut self,
        key: (vizier_core::ActorId, vizier_core::ClientCommandId),
        meta: MagicCommandMeta,
        command: MagicCommand,
        context: PendingTriggerTargetResume,
    ) -> MagicOutcome {
        let PendingTriggerTargetResume {
            subject,
            origin_meta,
            origin_player,
            decision_player,
            groups,
            announced_choices,
            selections,
        } = context;
        let Some(selections) = selections else {
            return rejected(CommandRejection::IllegalTargetDecision);
        };
        let Some(target_choices) = super::target_selection::validate(&groups, &selections) else {
            return rejected(CommandRejection::IllegalTargetDecision);
        };
        if !Self::target_choices_match_groups(&target_choices, &groups) {
            return rejected(CommandRejection::IllegalTargetDecision);
        }
        let mut choices = announced_choices;
        choices.target_groups.extend(target_choices.target_groups);
        choices.divisions.extend(target_choices.divisions);
        if decision_player != origin_player {
            choices.set_target_chooser(Some(decision_player));
        }
        let opponent_groups = self.target_groups_with_chooser(
            subject,
            &choices,
            &self.legal_target_groups_for_subject_with_choices(subject, &choices),
            vizier_content_magic::TargetChooser::OpponentChosenByAbilityController,
            None,
        );
        if decision_player == origin_player && !opponent_groups.is_empty() {
            let outcome = self.suspend_for_opponent_target_groups(origin_meta, subject, choices);
            return self.record_resumed_outcome(key, meta, command, outcome);
        }
        if self
            .validate_in_flight_choices(subject, origin_player, &choices)
            .is_err()
        {
            return rejected(CommandRejection::IllegalTargetDecision);
        }
        let Some((before, source)) =
            self.state
                .objects()
                .get(subject.object())
                .and_then(|object| match &object.role {
                    ObjectRole::StackAbility(ability) => {
                        Some((ability.choices.clone(), ability.source.clone()))
                    }
                    _ => None,
                })
        else {
            return faulted(EngineFault::StackObject);
        };
        let record = self.ability_for_subject(subject).and_then(|ability| {
            super::modes_chosen::record(self.rules_query(), ability, &source, &choices.modes, &[])
        });
        let suspended = self.in_flight.take();
        let mut events = vec![MagicEventKind::StackChoicesChanged {
            object: subject.object(),
            before: Box::new(before),
            after: Box::new(choices),
        }];
        events.extend(record);
        let outcome = self.commit(meta, RulesSource::Object(source), events);
        if !outcome.accepted_boundary() {
            self.in_flight = suspended;
        } else if let Some(next) = self.in_flight.as_mut() {
            next.meta.actor = origin_meta.actor;
            next.meta.player = origin_meta.player;
            next.meta.origin = origin_meta.origin;
            next.refresh_hash();
        }
        self.record_resumed_outcome(key, meta, command, outcome)
    }

    fn resume_copy_target(
        &mut self,
        meta: MagicCommandMeta,
        command: &MagicCommand,
        subject: super::in_flight::InFlightSubject,
        groups: &[super::PendingTargetGroup],
    ) -> MagicOutcome {
        let selected_choices = match command {
            MagicCommand::ChooseTargets {
                groups: selections, ..
            } => {
                if selections
                    .iter()
                    .any(|selection| !selection.divisions.is_empty())
                {
                    return rejected(CommandRejection::IllegalTargetDecision);
                }
                let Some(choices) = super::target_selection::validate(groups, selections) else {
                    return rejected(CommandRejection::IllegalTargetDecision);
                };
                Some(choices)
            }
            MagicCommand::DecisionCancellation { .. } => None,
            _ => return faulted(EngineFault::DecisionRouting),
        };
        // Preserve the originating command key while the in-flight record is
        // still available. Decision authority can differ from the actor whose
        // priority pass began resolution, so recomputing this after `take`
        // can address a new key and leave the suspended outcome orphaned.
        let key = self.resume_key(meta, command);
        let suspended = self.in_flight.take();
        let Some(decision_player) = suspended.as_ref().map(|cursor| cursor.decision_player) else {
            return faulted(EngineFault::DecisionRouting);
        };
        let outcome = super::copy_spell::finish_suspended(
            self,
            meta,
            subject.object(),
            decision_player,
            selected_choices.as_ref(),
        );
        // A choice of an opponent changes nothing before the next question.
        if !outcome.accepted_boundary() && !matches!(outcome, MagicOutcome::Suspended(_)) {
            self.in_flight = suspended;
        }
        self.record_resumed_outcome(key, meta, command.clone(), outcome)
    }

    fn resume_target_reassignment(
        &mut self,
        meta: MagicCommandMeta,
        command: &MagicCommand,
        subject: super::in_flight::InFlightSubject,
        groups: &[super::PendingTargetGroup],
    ) -> MagicOutcome {
        let selected_choices = match command {
            MagicCommand::ChooseTargets {
                groups: selections, ..
            } => {
                if selections
                    .iter()
                    .any(|selection| !selection.divisions.is_empty())
                {
                    return rejected(CommandRejection::IllegalTargetDecision);
                }
                let Some(choices) = super::target_selection::validate(groups, selections) else {
                    return rejected(CommandRejection::IllegalTargetDecision);
                };
                Some(choices)
            }
            MagicCommand::DecisionCancellation { .. } => None,
            _ => return faulted(EngineFault::DecisionRouting),
        };
        let key = self.resume_key(meta, command);
        let suspended = self.in_flight.take();
        let outcome = super::target_reassignment::finish_suspended(
            self,
            meta,
            subject.object(),
            selected_choices.as_ref(),
        );
        if !outcome.accepted_boundary() {
            self.in_flight = suspended;
        }
        self.record_resumed_outcome(key, meta, command.clone(), outcome)
    }
    /// A result-free check for an independent root rebuilding a pending pass.
    pub(in crate::game) fn stack_object_after_pass(&self, player: PlayerId) -> Option<ObjectId> {
        let PriorityState::Window { holder, passed, .. } = &self.active_flow().priority else {
            return None;
        };
        match priority::plan(self, *holder, passed, player)? {
            vizier_engine::priority::AfterPass::Resolve(top) => Some(top),
            vizier_engine::priority::AfterPass::Handoff { .. }
            | vizier_engine::priority::AfterPass::EmptyStack => None,
        }
    }

    pub(super) fn pass_priority(&mut self, meta: MagicCommandMeta) -> MagicOutcome {
        let PriorityState::Window {
            holder,
            started_with,
            passed,
            ..
        } = &self.active_flow().priority
        else {
            return rejected(CommandRejection::PriorityUnavailable);
        };
        let started_with = *started_with;
        let Some(progress) = priority::plan(self, *holder, passed, meta.player) else {
            return rejected(CommandRejection::NoPriority);
        };
        match progress {
            vizier_engine::priority::AfterPass::Handoff {
                holder: next,
                passed,
            } => self.commit_priority_handoff(
                meta,
                MagicEventKind::PriorityChanged {
                    game: self.state.active_game_id(),
                    flow: self.active_flow_id(),
                    before: self.active_flow().priority.clone(),
                    after: PriorityState::Window {
                        holder: next,
                        started_with,
                        passed,
                        revision: StateRevision(self.state.revision.0 + 1),
                    },
                },
            ),
            vizier_engine::priority::AfterPass::Resolve(top) => self.resolve_top(meta, top),
            vizier_engine::priority::AfterPass::EmptyStack => self.advance_empty_stack(meta),
        }
    }
    pub(super) fn resolve_spell(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        spell: &crate::state::SpellState,
    ) -> MagicOutcome {
        let Some(definition) = self.card_definition(object) else {
            return faulted(EngineFault::SpellDefinition);
        };
        let Some(face) = self
            .state
            .objects()
            .get(object)
            .and_then(|state| state.representation.card_like())
            .map(|card| card.face.face)
            .or_else(|| self.pack.default_face(definition).map(|face| face.id))
        else {
            return faulted(EngineFault::SpellDefinition);
        };
        if super::face_down_cast::is_face_down(self, object) {
            return self.resolve_permanent_spell(meta, object, spell.controller);
        }

        if self.pack.has_mutate()
            && let Some(outcome) = super::mutate::resolve(self, meta, object)
        {
            return outcome;
        }
        let adventure_spell =
            super::adventure_layout::is_adventure_spell(self.rules_query(), object);
        if !adventure_spell
            && (self.pack.is_aura_face(face) || super::bestow::bestowed(&self.state, object))
        {
            return self.resolve_aura_spell(meta, object, spell);
        }

        if !adventure_spell && self.pack.is_permanent_face(face) {
            return self.resolve_permanent_spell(meta, object, spell.controller);
        }
        let Some(ability) = self
            .rules_query()
            .resolving_spell_ability(object)
            .map(std::borrow::Cow::into_owned)
        else {
            return self.resolve_program_spell(meta, object, spell, Vec::new());
        };
        if !super::madness::valid_branch(self, object, spell, &ability) {
            return faulted(EngineFault::InvalidInFlightChoices);
        }
        if let Some(outcome) =
            target_legality::finish_if_all_targets_illegal(self, meta, object, spell, &ability)
        {
            return outcome;
        }
        // A spell for which no mode was chosen resolves and does nothing.
        if spell.choices.empty_modes_selected {
            return self.resolve_program_spell(meta, object, spell, Vec::new());
        }
        if ability.chooses_modes_on_resolution() && spell.choices.modes.is_empty() {
            use super::in_flight::InFlightSubject;
            return self.suspend_subject_for_modes(meta, InFlightSubject::ResolutionSpell(object));
        }
        if super::destruction_payment::is_damage_order_active(self, object) {
            return super::destruction_payment::resume_damage_order(self, meta, object, spell);
        }
        if let Some(subgame) = ability.resolution_subgame {
            return super::subgame_start::begin(self, meta, object, spell, subgame);
        }
        if let Some(outcome) =
            super::resolution_staged_spell::begin(self, meta, object, spell, &ability)
        {
            return outcome;
        }
        if let Some(outcome) = super::bolster::begin_spell(self, meta, object, spell) {
            return outcome;
        }
        if let Some(outcome) = super::amass::begin_spell(self, meta, object, spell) {
            return outcome;
        }
        if let Some(outcome) =
            super::resolution_evaluation::begin_spell(self, meta, object, spell, &ability)
        {
            return outcome;
        }
        let mut effective_spell = spell.clone();
        if let Some(outcome) = self.apply_resolution_number(meta, object, &mut effective_spell) {
            return outcome;
        }
        let spell = &effective_spell;
        if spell.choices.modes.len() > 1 {
            let Some(mut effects) = modal_multi::evaluate(self, object, spell, &ability) else {
                return faulted(EngineFault::ProgramEvaluation);
            };
            super::text_words::program_effects(
                self.rules_query(),
                &ObjectReference::Live(object),
                &mut effects,
            );
            return self.resolve_program_spell(meta, object, spell, effects);
        }
        let program_id = spell.program;
        let Some((program, verification)) = self.pack.verified_program(program_id) else {
            return faulted(EngineFault::MissingSpellProgram);
        };
        let parameters =
            if vizier_rules::decode_alternative_counted_tokens_and_life(program).is_some() {
                super::madness::counted_token_life_inputs(self, object, spell, &ability)
            } else {
                spell_program_inputs_for_source(
                    program,
                    &ability,
                    &spell.choices,
                    spell.controller,
                    &ObjectReference::Live(object),
                )
            };
        let Some(parameters) = parameters else {
            return faulted(EngineFault::ProgramEvaluation);
        };
        let mode_targets = ability.mode_choice.as_ref().and_then(|choice| {
            spell.choices.modes.first().and_then(|selected| {
                choice
                    .modes
                    .iter()
                    .find(|mode| mode.ordinal == selected.0)
                    .map(|mode| mode.targets.as_slice())
            })
        });
        let queries = AbilityTargetQueries {
            observation: crate::game::query::TargetObservation::default(),
            query: self.rules_query(),
            ability: ability.id,
            groups: mode_targets.unwrap_or(&ability.targets),
            choices: &spell.choices,
            source_controller: spell.controller,
            source: ObjectReference::Live(object),
            variables: Some(&spell.choices.variables),
            settled: None,
        };
        let result = evaluate_verified(
            &queries,
            self.pack.ruleset(),
            program,
            verification,
            parameters,
        );
        let Ok(mut effects) = result else {
            return faulted(EngineFault::ProgramEvaluation);
        };
        super::text_words::program_effects(
            self.rules_query(),
            &ObjectReference::Live(object),
            &mut effects,
        );
        self.resolve_program_spell(meta, object, spell, effects)
    }
    fn resolve_aura_spell(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        spell: &crate::state::SpellState,
    ) -> MagicOutcome {
        let Some(ability) = self.rules_query().aura_spell_ability(object) else {
            return faulted(EngineFault::UnsupportedSpellProgram);
        };
        let Some(target @ (TargetRef::Object(_) | TargetRef::Player(_))) =
            spell.choices.targets().next()
        else {
            return faulted(EngineFault::ProgramEvaluation);
        };
        let legal = target_matches(
            self,
            &ability.targets[0].predicate,
            spell.controller,
            &ObjectReference::Live(object),
            Some(&spell.choices.variables),
            target,
        );
        if !legal && super::bestow::bestowed(&self.state, object) {
            return self.resolve_permanent_spell(meta, object, spell.controller);
        }
        // A legal target can still refuse the Aura's attachment as it enters
        // (CR 303.4i). Bestow changes back only when the target is illegal.
        let attachment_prohibited = if legal && let TargetRef::Object(target) = target {
            match crate::state::aura_attachment_prohibited(
                &self.state,
                self.pack.catalog(),
                &self.characteristic_rules,
                *target,
                object,
                false,
            ) {
                Ok(prohibited) => prohibited,
                Err(_) => return faulted(EngineFault::Characteristics),
            }
        } else {
            false
        };
        if !legal || attachment_prohibited {
            let Some(owner) = self.owner(object) else {
                return faulted(EngineFault::SpellOwner);
            };
            let request = match to_graveyard(self.rules_query(), object, owner) {
                Ok(request) => request,
                Err(error) => return faulted(error),
            };
            let Ok(batch) = self.zone_batch(&[request]) else {
                return faulted(EngineFault::ZoneChange);
            };
            return self.commit_with_state_based(
                meta,
                RulesSource::Object(ObjectReference::Live(object)),
                vec![
                    start_resolving(self, object),
                    MagicEventKind::ZoneChanged(batch),
                    stop_resolving(self, object),
                ],
                self.priority_starter(),
            );
        }
        self.resolve_permanent_spell(meta, object, spell.controller)
    }
    fn resolve_permanent_spell(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        controller: PlayerId,
    ) -> MagicOutcome {
        let Some(definition) = self.card_definition(object) else {
            return faulted(EngineFault::SpellDefinition);
        };
        if super::face_down_cast::is_face_down(self, object) {
            return match super::entry_stored_integer::choice(self, object) {
                Ok(Some(_)) => {
                    super::entry_stored_integer::resolve_spell(self, meta, object, controller)
                }
                Ok(None) => self.finish_permanent_spell(meta, object, controller, Vec::new()),
                Err(error) => faulted(error),
            };
        }
        if super::copy_entry::applies(self, object) {
            return super::copy_entry::resolve_spell(self, meta, object, controller);
        }
        if self.pack.entry_characteristics(definition).is_some() {
            return super::entry_characteristics::resolve_spell(self, meta, object, controller);
        }
        if super::entry_life_payment::has_choice(self, object) {
            return super::entry_life_payment::resolve_spell(self, meta, object, controller);
        }
        if super::tribute::applicable(self, object) {
            return super::tribute::begin_spell(self, meta, object, controller);
        }
        match super::entry_stored_integer::choice(self, object) {
            Ok(Some(_)) => {
                return super::entry_stored_integer::resolve_spell(self, meta, object, controller);
            }
            Ok(None) => {}
            Err(error) => return faulted(error),
        }
        self.finish_permanent_spell(meta, object, controller, Vec::new())
    }
    pub(in crate::game) fn resolve_program_spell(
        &mut self,
        meta: MagicCommandMeta,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        effects: Vec<ProgramEffect>,
    ) -> MagicOutcome {
        let (random_mutations, effects) =
            match super::triggers::expand_standalone_random_outcomes(self, effects) {
                Ok(expanded) => expanded,
                Err(code) => return faulted(code),
            };
        if let Some(outcome) = super::counter_unless_paid::begin_for_effects(
            self,
            meta,
            spell_object,
            effects.as_slice(),
        ) {
            return outcome;
        }
        if let Some(outcome) =
            super::combat_target_payment::begin_spell(self, meta, spell_object, spell, &effects)
        {
            return outcome;
        }
        if let Some(outcome) = destruction::begin_payment(self, meta, spell_object, &effects) {
            return outcome;
        }
        if let Some(outcome) =
            self.resolve_target_relation_spell(meta, spell_object, effects.as_slice())
        {
            return outcome;
        }
        if let [
            effect @ (ProgramEffect::CopyStackObject { .. }
            | ProgramEffect::CopyStackObjectForEach { .. }),
        ] = effects.as_slice()
        {
            return super::copy_spell::resolve_spell_copies(
                self,
                meta,
                spell_object,
                spell,
                effect,
            );
        }
        if let [ProgramEffect::CopyTargetSpell { target, .. }] = effects.as_slice() {
            return super::copy_spell::resolve_spell(self, meta, spell_object, spell, target);
        }
        if let Some(outcome) = super::cloak_pile::resolve(self, meta, spell_object, &effects) {
            return outcome;
        }
        if super::library_search::handles(&effects) {
            return super::library_search::resolve_spell(self, meta, spell_object, spell);
        }
        if super::library_top_reorder::handles(&effects) {
            return super::library_top_reorder::resolve_spell(self, meta, spell_object, spell);
        }
        if super::repeated_graveyard_choice::handles(&effects) {
            return super::repeated_graveyard_choice::resolve_spell(self, meta, spell_object);
        }
        if super::ordered_zone_move::handles(&effects) {
            return super::ordered_zone_move::resolve_spell(self, meta, spell_object);
        }
        if super::plot_library::handles(&effects) {
            return super::plot_library::begin(self, meta, spell_object);
        }
        if super::library_top_exile::handles(&effects) {
            return super::library_top_exile::resolve_spell(
                self,
                meta,
                spell_object,
                spell,
                &effects,
            );
        }
        if let [
            ProgramEffect::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount {
                targets,
                maximum,
            },
        ] = effects.as_slice()
        {
            return super::destruction_count_damage::resolve(
                self,
                meta,
                spell_object,
                spell,
                targets,
                *maximum,
            );
        }
        if let [ProgramEffect::ForcedLandManaTransfer { target, maximum }] = effects.as_slice() {
            return super::forced_mana_transfer::begin(self, meta, spell_object, target, *maximum);
        }
        if let Some(outcome) =
            super::resolution_dispatch::resolve(self, meta, spell_object, spell, &effects)
        {
            return outcome;
        }
        if let Some(outcome) =
            super::text_word_choice::begin(self, meta, spell_object, spell, &effects)
        {
            return outcome;
        }
        if let Some(target) = single_tap_state_choice_target(&effects) {
            return self.suspend_resolution_for_tap_state_choice(
                meta,
                spell_object,
                spell.controller,
                target,
            );
        }
        let combat_trigger_abilities = super::schedule::resolved_spell_combat_trigger_abilities(
            self.rules_query(),
            spell_object,
        );
        let continuous_count =
            match super::effect_creation::created_effect_count(self.rules_query(), &effects) {
                Ok(count) => count + combat_trigger_abilities.len(),
                Err(error) => return faulted(error),
            };
        let Ok(effect_ids) = self
            .state
            .effects()
            .next_ids_with_limit(continuous_count, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        else {
            return faulted(EngineFault::EffectIdentity);
        };
        let mut plan = SpellResolutionPlan {
            reveal_grants: Vec::new(),
            mutations: resolving_mutations(self, spell_object),
            after: Vec::new(),
            before_requests: Vec::new(),
            middle_mutations: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
            draws: Vec::new(),
            random_discards: Vec::new(),
            requests: Vec::new(),
            recipients: Vec::new(),
            source_assignments: Vec::new(),
            fight_after_modifier: None,
            from_each_after_modifier: Vec::new(),
            effect_ids: effect_ids.into_iter(),
            arrivals: Vec::new(),
            turn_before: self.active_flow().turn.clone(),
            turn_after: self.active_flow().turn.clone(),
        };
        plan.mutations.extend(random_mutations);
        for effect in effects {
            if let Err(code) = self.plan_program_effect(spell_object, spell, effect, &mut plan) {
                return faulted(code);
            }
        }
        if let Err(code) = super::schedule::arm_resolved_spell_combat_triggers(
            self,
            spell_object,
            spell,
            combat_trigger_abilities,
            &mut plan,
        ) {
            return faulted(code);
        }
        super::core_action_plan::coalesce_mana(&mut plan.mutations);
        if plan.turn_before != plan.turn_after {
            plan.mutations.push(MagicEventKind::TurnChanged {
                game: self.state.active_game_id(),
                flow: self.active_flow_id(),
                before: plan.turn_before.clone(),
                after: plan.turn_after.clone(),
            });
        }
        if let Some(outcome) =
            self.resolve_damage_after_spell_effects(meta, spell_object, &mut plan)
        {
            return outcome;
        }
        self.finish_instant_with_reveals(
            meta,
            spell_object,
            InstantResolutionEffects {
                mutations: plan.mutations,
                after: plan.after,
                before_zone_change_batches: plan.before_requests,
                conditional_zone_moves: plan.conditional_zone_moves,
                library_edits: plan.library_edits,
                draws: plan.draws,
                random_discards: plan.random_discards,
                requests: plan.requests,
            },
            plan.middle_mutations,
            plan.reveal_grants,
        )
    }

    fn resolve_target_relation_spell(
        &mut self,
        meta: MagicCommandMeta,
        spell_object: ObjectId,
        effects: &[ProgramEffect],
    ) -> Option<MagicOutcome> {
        match effects {
            [ProgramEffect::ReassignDefendingBlocker { target }] => {
                Some(self.resolve_combat_reassignment(meta, spell_object, target))
            }
            [ProgramEffect::AttachTargetToTarget { attachment, target }] => Some(
                super::attach_object::resolve_spell(self, meta, spell_object, attachment, target),
            ),
            _ if effects
                .iter()
                .any(|effect| matches!(effect, ProgramEffect::RetargetStackObject { .. })) =>
            {
                super::target_reassignment::sequence(effects.to_vec()).map(|sequence| {
                    super::target_reassignment::resolve_spell(self, meta, spell_object, sequence)
                })
            }
            _ => None,
        }
    }

    fn plan_program_effect(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        effect: ProgramEffect,
        plan: &mut SpellResolutionPlan,
    ) -> Result<(), EngineFault> {
        if self.plan_common_program_effect(spell_object, spell, &effect, plan)? {
            return Ok(());
        }
        self.plan_remaining_program_effect(spell_object, spell, effect, plan)
    }
    fn plan_remaining_program_effect(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        effect: ProgramEffect,
        plan: &mut SpellResolutionPlan,
    ) -> Result<(), EngineFault> {
        if token::plan(self, spell_object, &effect, plan)? {
            return Ok(());
        }
        if planning::plan_created_effect(self, spell_object, spell, &effect, plan)? {
            return Ok(());
        }
        match effect {
            ProgramEffect::AttachTargetToTarget {
                attachment: TargetRef::Object(attachment),
                target,
            } => {
                plan.mutations.extend(super::attach_object::source_events(
                    self,
                    &ObjectReference::Live(attachment),
                    &target,
                )?);
            }
            ProgramEffect::AttachSourceToTarget { target } => {
                plan.mutations.extend(super::attach_object::source_events(
                    self,
                    &ObjectReference::Live(spell_object),
                    &target,
                )?);
            }
            ProgramEffect::Fight { first, second } => {
                super::fight::plan(self, first, second, plan)?;
            }
            ProgramEffect::DamageFromEach(proposal) => {
                // Each dealer deals its power as the effects before this one
                // leave it (rule 608.2c).
                if matches!(
                    plan.mutations.last(),
                    Some(MagicEventKind::EffectCreated(_))
                ) {
                    plan.from_each_after_modifier.push(proposal);
                } else {
                    self.rules_query()
                        .plan_damage_from_each(&proposal, &mut plan.source_assignments)?;
                }
            }
            ProgramEffect::Damage { target, amount }
            | ProgramEffect::DamageCannotBePreventedOrRedirectedIfCreature { target, amount } => {
                plan_damage(self, &target, amount, plan)?;
            }
            ProgramEffect::ReplaceBlockDeclarationWithRandomPiles { controller } => {
                super::random_block_assignment::plan_effect(
                    self,
                    spell_object,
                    spell,
                    controller,
                    plan,
                )?;
            }
            ProgramEffect::Destroy {
                selection,
                regeneration_allowed,
            } => {
                extend_destruction(
                    plan,
                    self.destruction_plan(selection, regeneration_allowed)?,
                );
            }
            ProgramEffect::Proposal(EvaluatedProposal::ZoneMove(movement)) => {
                planning::plan_zone_move(self, &movement, plan)?;
            }
            ProgramEffect::Proposal(EvaluatedProposal::ZoneMoveBatch { moves }) => {
                planning::plan_zone_move_batch(self, moves, plan)?;
            }
            ProgramEffect::Proposal(EvaluatedProposal::Damage { target, amount }) => {
                super::damage_order::plan_damage(self, &target, amount, plan)?;
            }
            ProgramEffect::Proposal(EvaluatedProposal::DamageBatch { recipients }) => {
                planning::plan_damage_batch(self, recipients, plan)?;
            }
            ProgramEffect::ChangeTextWords { .. }
            | ProgramEffect::TapLandsControlledByTargetPlayer { .. }
            | ProgramEffect::EmptyTargetPlayerManaPool { .. }
            | ProgramEffect::ForcedLandManaTransfer { .. }
            | ProgramEffect::ChooseTappedState { .. }
            | ProgramEffect::ScheduleProgram { .. }
            | ProgramEffect::ProgramForObjectControllerSchedule { .. }
            | ProgramEffect::ScheduleCancellableProgram { .. }
            | ProgramEffect::CreateDelayedTriggeredAbility { .. }
            | ProgramEffect::RoomDoorChange { .. }
            | ProgramEffect::AdvanceClassLevel { .. }
            | ProgramEffect::SetStoredInteger { .. }
            | ProgramEffect::Proposal(
                EvaluatedProposal::CounterChange { .. }
                | EvaluatedProposal::CounterChangeBatch { .. },
            )
            | ProgramEffect::CounterChange { .. }
            | ProgramEffect::ChangeSpell(_)
            | ProgramEffect::CreateRuleEffect { .. }
            | ProgramEffect::ForbidDamagePrevention { .. }
            | ProgramEffect::GrantPlay(_)
            | ProgramEffect::ZoneMoveThen { .. }
            | ProgramEffect::RelocateObject { .. }
            | ProgramEffect::CreateToken { .. }
            | ProgramEffect::TokenCreationWithSourceAttachment { .. }
            | ProgramEffect::TokenCreationAttached { .. }
            | ProgramEffect::Embalm { .. }
            | ProgramEffect::CopyObjectTokens { .. }
            | ProgramEffect::CopyObjectWithBaseStats { .. }
            | ProgramEffect::JobSelect { .. }
            | ProgramEffect::CreateCopyToken { .. }
            | ProgramEffect::CreateReplacementEffect { .. }
            | ProgramEffect::ReplaceNextGameLoss { .. }
            | ProgramEffect::RestrictObjectUntap { .. } => {
                unreachable!("planned above")
            }
            ProgramEffect::CreatePreventionShield { target, amount } => {
                self.plan_prevention_shield(spell_object, spell, &target, amount, plan)?;
            }
            effect @ ProgramEffect::PreventionShieldWithCounterRider { .. } => {
                self.plan_prevention_counter_rider_effect(spell_object, spell, effect, plan)?;
            }
            effect @ (ProgramEffect::CombatShield
            | ProgramEffect::CreateObjectCombatDamagePrevention { .. }
            | ProgramEffect::CreateSourceCombatDamagePrevention { .. }
            | ProgramEffect::CreateObjectDamagePrevention { .. }
            | ProgramEffect::CreateDamageEffect(_)
            | ProgramEffect::PreventControllerDamageFromFlyingCreatures
            | ProgramEffect::PreventPlayerDamageFromAttackingCreaturesWithoutFlying {
                ..
            }
            | ProgramEffect::CreatePreventionPaymentPermission { .. }) => {
                self.plan_queried_prevention(spell_object, spell, effect, plan)?;
            }
            effect @ ProgramEffect::CreateLifePaidManaPermission { .. } => {
                self.plan_life_paid_mana_permission_effect(spell_object, spell, effect, plan)?;
            }
            ProgramEffect::CreateDepartureExileReplacement { objects } => {
                plan.mutations
                    .extend(super::zone_move_followups::departure_exile_events(
                        self.rules_query(),
                        &mut plan.effect_ids,
                        &ObjectReference::Live(spell_object),
                        spell.controller,
                        spell.program,
                        &objects,
                    )?);
            }
            ProgramEffect::CreateDyingCreatureExileReplacement { target, duration } => {
                self.plan_dying_creature_exile_replacement(
                    spell_object,
                    spell,
                    &target,
                    duration,
                    plan,
                )?;
            }
            ProgramEffect::LifeChange { player, amount } => {
                planning::plan_life(self, player, amount, plan)?;
            }
            ProgramEffect::ExchangeLifeTotals {
                players,
                maximum_difference,
            } => {
                planning::plan_life_exchange(self, players, maximum_difference, plan)?;
            }
            ProgramEffect::GainLifeFromResolvedDamageBoundedByRecipient { player, result } => {
                let amount =
                    super::damage_result_life_gain::bounded_life_gain(self, spell_object, &result)?;
                planning::plan_life(self, player, amount, plan)?;
            }
            ProgramEffect::Proposal(EvaluatedProposal::Draw { player, count }) => {
                push_draw(plan, player, count);
            }
            ProgramEffect::DrawRevealDiscardUnlessCardTypes {
                player,
                allowed_type_mask,
            } => planning::push_draw_observation(plan, player, allowed_type_mask),
            ProgramEffect::CreateContinuousEffect {
                resolution,
                ability,
                duration,
                captures,
            } => self.plan_continuous_effect(
                spell_object,
                spell,
                &super::effect_creation::ContinuousEffectRequest {
                    ability,
                    resolution,
                    duration,
                    captures: &captures,
                },
                plan,
            )?,
            ProgramEffect::EntryContinuousEffect {
                movement,
                resolution,
                ability,
                duration,
                captures,
            } => self.plan_entry_effect(
                spell_object,
                spell,
                &movement,
                &super::effect_creation::ContinuousEffectRequest {
                    ability,
                    resolution,
                    duration,
                    captures: &captures,
                },
                plan,
            )?,
            ProgramEffect::ConsultLibraryForNamedCard {
                player,
                name,
                initial_exile,
            } => {
                plan.conditional_zone_moves.push(
                    super::command::ConditionalZoneMovePlan::ConsultLibrary {
                        player,
                        name,
                        initial_exile,
                    },
                );
            }
            ProgramEffect::CoreAction(action) => {
                self.plan_core_action(spell_object, spell, &action, plan)?;
            }
            ProgramEffect::ForceBlockAllAttackers { target } => {
                super::forced_blocking::plan(self, spell_object, spell, &target, plan)?;
            }
            effect => {
                debug_assert!(Self::invalid_spell_resolution_effect(&effect));
                return Err(EngineFault::InvalidResolutionEffect);
            }
        }
        Ok(())
    }

    fn invalid_spell_resolution_effect(effect: &ProgramEffect) -> bool {
        matches!(
            effect,
            ProgramEffect::RevealObjects { .. }
                | ProgramEffect::RecordChosenValue { .. }
                | ProgramEffect::ValueChoice { .. }
                | ProgramEffect::ManaPayment(_)
                | ProgramEffect::DamageEachPlayerUnlessPays { .. }
                | ProgramEffect::CounterTargetUnlessControllerPays { .. }
                | ProgramEffect::CounterTargetUnlessControllerPaysAlternatives { .. }
                | ProgramEffect::AttachedObjectDestructionPayment { .. }
                | ProgramEffect::DamageWithResult { .. }
                | ProgramEffect::GainLifeEqualToDamageDealtBoundedByRecipient { .. }
                | ProgramEffect::SetObjectTappedIfDamageDealtToTarget { .. }
                | ProgramEffect::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount { .. }
                | ProgramEffect::DestroyObjectsThenDamageControllersUnlessPaid { .. }
                | ProgramEffect::LifePaymentProtectedObjectSet { .. }
                | ProgramEffect::CombatTargetPayment { .. }
                | ProgramEffect::CreateChosenSourcePreventionShield { .. }
                | ProgramEffect::CreateSourceDamagePreventionShield
                | ProgramEffect::CreateChosenSourceDamageRedirection { .. }
                | ProgramEffect::PreventChosenSourceDamageToTarget { .. }
                | ProgramEffect::CreateChosenSourceDamageReflection
                | ProgramEffect::ChooseDamageSource { .. }
                | ProgramEffect::CreateDamageRedirectionToPlayer { .. }
                | ProgramEffect::RedirectAttachedDamageToTarget { .. }
                | ProgramEffect::CreateChosenUnblockedCombatPreventionShield { .. }
                | ProgramEffect::CreateChosenSourcePreventionAndLifeShield
                | ProgramEffect::ChosenSourceDamageHalfPrevention
                | ProgramEffect::DealSacrificedCreaturesPowerDamageAndExile { .. }
                | ProgramEffect::MarkLandWithCounterType { .. }
                | ProgramEffect::ArmCounterCleanup { .. }
                | ProgramEffect::AnyPlayerMaySacrificePermanentsOrTakeDamage { .. }
                | ProgramEffect::ChooseAndDestroyOneObject { .. }
                | ProgramEffect::MoveAttachedObject { .. }
                | ProgramEffect::MayAttachObject { .. }
                | ProgramEffect::ReassignDefendingBlocker { .. }
                | ProgramEffect::RetargetStackObject { .. }
                | ProgramEffect::AttachTargetToTarget { .. }
                | ProgramEffect::ReversibleAuraForm { .. }
                | ProgramEffect::DetachSource
                | ProgramEffect::DetachAttachedObject
                | ProgramEffect::ReassignBlocksBetweenAttackers { .. }
                | ProgramEffect::CopyStackObject { .. }
                | ProgramEffect::CopyTargetSpell { .. }
                | ProgramEffect::CopyStackObjectForEach { .. }
                | ProgramEffect::CopyResolvingSpell { .. }
                | ProgramEffect::DemonstrateCopy { .. }
                | ProgramEffect::BecomeCopyOfTarget { .. }
                | ProgramEffect::PartitionDefendersAndRestrictBlocks
                | ProgramEffect::ControlPlayerToPlayChosenHandCard { .. }
                | ProgramEffect::EqualizeLandHandCreatureCounts { .. }
                | ProgramEffect::MayCastCreatureCardFaceDown { .. }
                | ProgramEffect::Haunt { .. }
                | ProgramEffect::ResolveCascade
                | ProgramEffect::ResolveDiscover { .. }
                | ProgramEffect::ResolveMadness
                | ProgramEffect::MiracleCastInstruction
                | ProgramEffect::ResolveRebound
                | ProgramEffect::CipherEncode
                | ProgramEffect::CipherCastCopy
                | ProgramEffect::ResolveRandomBinaryOutcome { .. }
                | ProgramEffect::SampleUncalledCoinsPerObject { .. }
                | ProgramEffect::RequireSourceAttackAtRandomOpponent { .. }
                | ProgramEffect::PlaceRandomMissingCounter { .. }
                | ProgramEffect::CoinFlipTargetSacrifice { .. }
                | ProgramEffect::RepeatCoinFlipDamage { .. }
                | ProgramEffect::ChangeCombatMembership { .. }
                | ProgramEffect::PhaseOutUntilSourceLeaves { .. }
                | ProgramEffect::ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps { .. }
                | ProgramEffect::ExileSetUntilSourceLeaves { .. }
                | ProgramEffect::ExileGroupUntilNextEndStep { .. }
                | ProgramEffect::ReturnDelayedExileGroup { .. }
                | ProgramEffect::ImprintExiledTarget { .. }
                | ProgramEffect::Champion { .. }
                | ProgramEffect::ReturnChampion { .. }
                | ProgramEffect::RetainExiledTargetForSource { .. }
                | ProgramEffect::SacrificeSourceAndReturnLinkedExiles { .. }
        )
    }

    fn plan_core_action(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        action: &super::evaluator::CoreActionEffect,
        plan: &mut SpellResolutionPlan,
    ) -> Result<(), EngineFault> {
        let source =
            super::core_action_plan::CoreActionSource::for_spell(self, spell_object, spell);
        super::core_action_plan::plan(self, &source, action, &mut plan.core_sink())
    }

    fn plan_common_program_effect(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        effect: &ProgramEffect,
        plan: &mut SpellResolutionPlan,
    ) -> Result<bool, EngineFault> {
        if planning::plan_object_value(self, spell_object, effect, plan)? {
            return Ok(true);
        }
        if super::resolve_targets::plan_early_effect(self, effect, plan)? {
            return Ok(true);
        }
        if super::combat_effect::plan(self, effect, &mut plan.mutations)? {
            return Ok(true);
        }
        if super::rule_query_effect::plan_spell(self, spell_object, spell, effect, plan)? {
            return Ok(true);
        }
        if super::damage_prevention_prohibition::plan_spell(
            self,
            spell_object,
            spell,
            effect,
            plan,
        )? {
            return Ok(true);
        }
        if let ProgramEffect::GrantPlay(requested) = effect {
            super::play_grant::create(
                self,
                &mut plan.effect_ids,
                &ObjectReference::Live(spell_object),
                spell.controller,
                spell.program,
                requested,
                &mut plan.mutations,
            )?;
            return Ok(true);
        }
        if let ProgramEffect::ChangeSpell(requested) = effect {
            let origin = super::spell_change::Origin {
                source: &ObjectReference::Live(spell_object),
                controller: spell.controller,
                program: spell.program,
                ability: self.spell_ability(spell_object),
            };
            plan.mutations.extend(super::spell_change::create(
                self.rules_query(),
                &mut plan.effect_ids,
                &origin,
                requested,
            )?);
            return Ok(true);
        }
        if schedule_effects::plan(self, spell_object, spell, effect, plan)? {
            return Ok(true);
        }
        if planning::plan_stored_integer(self, spell_object, effect, plan)? {
            return Ok(true);
        }
        if self.plan_relocate_object_effect(spell_object, spell, effect, plan)? {
            return Ok(true);
        }
        if planning::plan_conditional_zone_move(self, effect, plan)? {
            return Ok(true);
        }
        if planning::plan_counter_change(self, effect, plan)? {
            return Ok(true);
        }
        Ok(false)
    }

    fn plan_relocate_object_effect(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        effect: &ProgramEffect,
        plan: &mut SpellResolutionPlan,
    ) -> Result<bool, EngineFault> {
        let ProgramEffect::RelocateObject {
            target,
            destination,
            controller,
            followups,
        } = effect
        else {
            return Ok(false);
        };
        let relocation = super::zone_move_followups::RelocationPlan {
            source: ObjectReference::Live(spell_object),
            program: spell.program,
            target,
            destination: *destination,
            controller: *controller,
            followups,
            arrivals: &plan.arrivals,
        };
        if let Some(zone_move) =
            super::zone_move_followups::plan(self, &relocation, &mut plan.effect_ids)?
        {
            plan.conditional_zone_moves.push(zone_move);
        }
        Ok(true)
    }

    fn plan_life_paid_mana_permission(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        request: super::life_paid_mana::LifePaidManaPermissionRequest,
        plan: &mut SpellResolutionPlan,
    ) -> Result<(), EngineFault> {
        let effect_id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        plan.mutations.push(super::life_paid_mana::permission_event(
            self,
            effect_id,
            spell_object,
            spell,
            request,
        ));
        Ok(())
    }
    fn plan_continuous_effect(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        request: &super::effect_creation::ContinuousEffectRequest<'_>,
        plan: &mut SpellResolutionPlan,
    ) -> Result<(), EngineFault> {
        let source = ObjectReference::Live(spell_object);
        super::effect_creation::push_continuous_effect(
            self,
            &mut plan.effect_ids,
            super::effect_creation::ContinuousEffectContext {
                color_words: None,
                source_object: &source,
                duration_source: &source,
                controller: spell.controller,
                provenance_program: spell.program,
            },
            request,
            &mut plan.mutations,
        )
    }
    fn plan_entry_effect(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        movement: &crate::state::EvaluatedZoneMove,
        request: &super::effect_creation::ContinuousEffectRequest<'_>,
        plan: &mut SpellResolutionPlan,
    ) -> Result<(), EngineFault> {
        let source = ObjectReference::Live(spell_object);
        super::entry_effects::plan(
            self.rules_query(),
            super::effect_creation::ContinuousEffectContext {
                color_words: None,
                source_object: &source,
                duration_source: &source,
                controller: spell.controller,
                provenance_program: spell.program,
            },
            movement,
            request,
            &mut plan.effect_ids,
            &mut plan.arrivals,
            &mut plan.mutations,
        )
    }
    fn plan_prevention_shield(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        target: &TargetRef,
        amount: i64,
        plan: &mut SpellResolutionPlan,
    ) -> Result<(), EngineFault> {
        if amount == 0 {
            return Ok(());
        }
        if amount < 0 {
            return Err(EngineFault::ProgramEvaluation);
        }
        let effect_id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        plan.mutations.push(super::prevention::shield_event(
            self,
            effect_id,
            spell_object,
            spell.controller,
            spell.program,
            target,
            amount,
        )?);
        Ok(())
    }

    /// `actor` is the player whose spell or ability taps the permanent.
    pub(super) fn set_tapped_mutation(
        &self,
        target: &TargetRef,
        tapped: bool,
        actor: Option<PlayerId>,
    ) -> Result<Option<MagicEventKind>, EngineFault> {
        let mut mutations = Vec::new();
        super::trigger_tapped::push_mutation(
            self.rules_query(),
            None,
            target,
            tapped,
            actor,
            &mut mutations,
        )?;
        Ok(mutations.pop())
    }
}

include!("resolve_tail.rs");
