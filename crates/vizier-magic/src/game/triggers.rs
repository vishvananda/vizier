use super::command::{BoundaryPlan, faulted};
use super::evaluator::{CoreActionEffect, ProgramEffect};
use super::query::CORE_SPELL_PROGRAM;
use super::resolve::{start_resolving, stop_resolving};
pub(super) use super::trigger_reference::resolution_trigger_player;
use super::trigger_reference::{card_definition, object_controller};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    AbilityInstanceId, EffectId, MagicEventKind, MagicState, ObjectReference, ObjectRole,
    ObjectState, PaymentRecord, PendingTrigger, RulesSource, StackAbilityKind, StackAbilityState,
    StackChoices, TargetRef, TriggerId, TypedValue, ZoneChangeRequest, ZoneKind,
};
use std::collections::BTreeMap;
use vizier_content_magic::{
    AbilityDefinition, ModeChooser, ResolutionNumberExpression, ResolutionPaymentOutcome,
    ResolutionSacrificeOutcome, SourceTapCondition, TriggerCapture,
};
use vizier_core::{CheckedI64, EventSeq, ObjectId, PlayerId};
#[path = "triggers_basic_effect.rs"]
mod basic_effect;
#[path = "triggers_evaluation.rs"]
mod evaluation;
pub(super) use evaluation::{
    awaits_modes, conditional_stack_effects, evaluate_stack_program, new_stack_evaluation,
    new_stack_evaluation_with_choices, resolution_condition_holds, resolves_without_attachment,
    resume_stack_evaluation, selected_resolution_program, stack_effects, stack_parameters,
};
#[path = "triggers_observation.rs"]
pub(super) mod observation;
#[path = "triggers_payment.rs"]
mod payment;
#[path = "trigger_resolution_effects.rs"]
mod resolution_effects;
#[path = "triggers_special_resolution.rs"]
mod special_resolution;
#[path = "trigger_spell_ordinal.rs"]
mod spell_ordinal;
pub(super) use resolution_effects::{
    choose_activated_resolution_mode, continue_attacker_ability_payment,
    finish_resolution_ability_effects, resolution_ability_effects,
};
#[path = "resolution_repetition.rs"]
pub(super) mod resolution_repetition;
pub(super) use payment::resolving_ability;
#[path = "triggers_destroy_unless_paid.rs"]
pub(super) mod destroy_unless_paid;
#[path = "triggers_each_player_damage_payment.rs"]
pub(super) mod each_player_damage_payment;
#[path = "triggers_plan.rs"]
mod plan;
use plan::EvaluatedEffects;
pub(in crate::game) use plan::payment_prefix;
pub(super) use plan::plan_evaluated_chunk;
#[path = "triggers_control_change.rs"]
mod control_change;
#[path = "triggers_state.rs"]
mod state;
#[path = "triggers_step.rs"]
mod step;
#[path = "triggers_step_attachment.rs"]
mod step_attachment;
#[path = "trigger_boundary_match.rs"]
mod step_boundary;
#[path = "trigger_step_sources.rs"]
pub(super) mod step_sources;
#[path = "triggers_targets.rs"]
mod targets;
pub(in crate::game) use targets::all_selected_targets_illegal;
#[path = "triggers_controller.rs"]
pub(super) mod trigger_controller;
#[path = "triggers_variable.rs"]
mod variable;
pub(super) use control_change::{
    collect_controller_change_triggers, has_printed_watcher, snapshot_controller_changes,
};
pub(super) use state::collect_state_triggers;
pub(super) use step::{BoundaryTriggerObservation, collect_boundary_triggers};
pub(super) use targets::selected_mode_targets;
struct ResolutionContext {
    applies: bool,
    program: Option<vizier_content_magic::ProgramId>,
    finalize: bool,
    choices: StackChoices,
    optional_destruction_choice: OptionalDestructionChoice,
    source_plan: super::payment::ManaSourcePaymentPlan,
    payment_change: Vec<MagicEventKind>,
    progress_change: Option<MagicEventKind>,
    zone_change_requests: Vec<ZoneChangeRequest>,
    payment_zone_changes: Vec<ZoneChangeRequest>,
}
pub(in crate::game) struct ResolutionPaymentContext {
    pub(in crate::game) choices: StackChoices,
    pub(in crate::game) source_plan: super::payment::ManaSourcePaymentPlan,
    pub(in crate::game) payment_change: Vec<MagicEventKind>,
    pub(in crate::game) zone_change_requests: Vec<ZoneChangeRequest>,
}
#[derive(Clone, Copy)]
enum OptionalDestructionChoice {
    NoDecision,
    Decided(Option<ObjectId>),
}
macro_rules! resolve_or_fault {
    ($result:expr) => {
        match $result {
            Ok(value) => value,
            Err(error) => return faulted(error),
        }
    };
}
impl MagicEngine {
    pub(super) fn resolve_stack_ability(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        ability: &StackAbilityState,
    ) -> MagicOutcome {
        let Some(definition) = self.pack.catalog().ability(ability.definition).cloned() else {
            return faulted(EngineFault::AbilityDefinition);
        };
        if !definition.chooses_modes_on_resolution()
            && let Some(outcome) =
                targets::unannounced_modal_outcome(self, meta, object, ability, &definition)
        {
            return outcome;
        }
        if ability.choices.empty_modes_selected {
            return self.resolve_empty_trigger_modes(meta, object, ability, &definition);
        }
        // Too few modes have a legal target for a raised minimum, so no mode
        // was chosen and the ability does nothing (rule 603.3c).
        if !ability.choices.modes_announced()
            && !definition.chooses_modes_on_resolution()
            && definition.mode_choice.as_ref().is_some_and(|choice| {
                choice.maximum_condition.is_some() || choice.chooser == ModeChooser::Random
            })
        {
            return self.finish_without_modes(meta, object, ability, &definition);
        }
        if let Some(outcome) =
            targets::all_illegal_targets_outcome(self, meta, object, ability, &definition)
        {
            return outcome;
        }
        if definition.chooses_modes_on_resolution()
            && let Some(outcome) =
                targets::unannounced_modal_outcome(self, meta, object, ability, &definition)
        {
            return outcome;
        }
        // An ability whose "if" is false as it resolves does nothing, and no
        // library choice of it is offered (rule 603.4).
        if special_resolution::chooses_from_library(self, ability, &definition) {
            match resolution_condition_holds(self.rules_query(), ability, &definition) {
                Ok(true) => {}
                Ok(false) => {
                    return special_resolution::resolve_without_choice(
                        self,
                        meta,
                        object,
                        ability,
                        &definition,
                    );
                }
                Err(error) => return faulted(error),
            }
        }
        if let Some(outcome) = special_resolution::begin_stack_ability(self, meta, object, ability)
        {
            return outcome;
        }
        if let Some(outcome) = self.begin_object_choice(meta, object, ability, &definition) {
            return outcome;
        }
        let mut effect_choices = StackChoices::default();
        if let Some(variable) =
            resolve_or_fault!(self.resolution_effect_variable(object)).filter(|_| {
                !super::player_counter_payment::is_payment(self.rules_query(), object)
                    && !super::chosen_life_payment::is_payment(self.rules_query(), object)
                    && definition.trigger.as_ref().is_none_or(|trigger| {
                        super::trigger_condition::resolution_holds(
                            self.rules_query(),
                            ability,
                            trigger,
                        )
                    })
            })
        {
            if variable.maximum > CheckedI64::ZERO
                || definition
                    .resolution_number_choice
                    .as_ref()
                    .is_some_and(|choice| {
                        matches!(
                            choice.maximum,
                            ResolutionNumberExpression::ActivationVariable { .. }
                        )
                    })
                || super::resolution_resource_payment::has_number_payment(
                    self.rules_query(),
                    object,
                )
            {
                return self.suspend_resolution_for_effect_variable(
                    meta,
                    object,
                    ability.controller,
                    variable,
                );
            }
            effect_choices
                .variables
                .insert(variable.id, CheckedI64::ZERO);
        }
        if let Some(outcome) = super::resolution_discard::begin(self, meta, object, ability) {
            return outcome;
        }
        if let Some(outcome) =
            super::resolution_permanent_selection::begin(self, meta, object, ability)
        {
            return outcome;
        }
        if let Some(outcome) = super::resolution_object_set_choice::begin_ability(
            self,
            meta,
            object,
            ability,
            &definition,
        ) {
            return outcome;
        }
        if let Some((player, candidates, _)) =
            super::resolution_object_choice::choice(self, ability, &definition)
        {
            if candidates.is_empty() {
                return self.resolve_stack_ability_object_choice_outcome(
                    meta,
                    object,
                    effect_choices,
                );
            }
            return self.suspend_resolution_for_object_choice(meta, object, player, candidates);
        }
        if let Some(payment) = &definition.resolution_payment
            && resolve_or_fault!(resolution_condition_holds(
                self.rules_query(),
                ability,
                &definition
            ))
        {
            if let Some(program) = payment.preparation_program {
                return self.resolve_stack_ability_effects(
                    meta,
                    object,
                    ability,
                    &definition,
                    ResolutionContext {
                        applies: true,
                        program: Some(program),
                        finalize: false,
                        choices: effect_choices,
                        optional_destruction_choice: OptionalDestructionChoice::NoDecision,
                        source_plan: super::payment::ManaSourcePaymentPlan::default(),
                        payment_change: Vec::new(),
                        progress_change: None,
                        zone_change_requests: Vec::new(),
                        payment_zone_changes: Vec::new(),
                    },
                );
            }
            let Some(player) =
                resolution_trigger_player(self.rules_query(), ability, payment.payer)
            else {
                if payment.payer == vizier_content_magic::TriggerPlayer::FirstWillingOpponent {
                    return self.resolve_stack_ability_payment_outcome(
                        meta,
                        object,
                        ResolutionPaymentOutcome::Declined,
                        StackChoices::default(),
                        super::payment::ManaSourcePaymentPlan::default(),
                        None,
                    );
                }
                return faulted(EngineFault::TriggerPlayer);
            };
            return super::resolution_payment_stage::begin_cost(
                self,
                meta,
                object,
                player,
                &payment.cost,
            );
        }
        if super::resolution_opponent_control::supports(self.rules_query(), ability) {
            return super::resolution_opponent_control::begin(self, meta, object, ability);
        }
        if let Some(outcome) = super::resolution_evaluation::begin(self, meta, object, ability) {
            return outcome;
        }
        if let Some(sacrifice) = definition.resolution_sacrifice.as_ref().filter(|_| {
            definition.trigger.as_ref().is_some_and(|trigger| {
                super::trigger_condition::resolution_holds(self.rules_query(), ability, trigger)
            })
        }) {
            return self.begin_resolution_sacrifice(meta, object, ability, sacrifice);
        }
        self.resolve_stack_ability_effects(
            meta,
            object,
            ability,
            &definition,
            ResolutionContext {
                applies: true,
                program: None,
                finalize: true,
                choices: effect_choices,
                optional_destruction_choice: OptionalDestructionChoice::NoDecision,
                source_plan: super::payment::ManaSourcePaymentPlan::default(),
                payment_change: Vec::new(),
                progress_change: None,
                zone_change_requests: Vec::new(),
                payment_zone_changes: Vec::new(),
            },
        )
    }
    /// The choice of an object that the ability asks for before its effects.
    fn begin_object_choice(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        ability: &StackAbilityState,
        definition: &vizier_content_magic::AbilityDefinition,
    ) -> Option<MagicOutcome> {
        match super::forced_sacrifice::instruction(self, ability) {
            Ok(Some(instruction)) => {
                return Some(super::forced_sacrifice::begin_sacrifice(
                    self,
                    meta,
                    object,
                    instruction,
                ));
            }
            Ok(None) => {}
            Err(error) => return Some(faulted(error)),
        }
        if super::combat_partition::is_ability(self, ability) {
            return Some(super::combat_partition::begin(self, meta, object, ability));
        }
        if let Some((player, candidates)) = super::optional_attachment::choice(self, ability) {
            if candidates.is_empty() {
                return Some(super::optional_attachment::finish(self, meta, object, None));
            }
            return Some(
                self.suspend_resolution_for_object_choice(meta, object, player, candidates),
            );
        }
        match super::optional_destruction::instruction(self, ability) {
            Ok(Some(instruction)) => {
                if instruction.candidates.is_empty() {
                    return Some(super::optional_destruction::finish(
                        self, meta, object, None,
                    ));
                }
                return Some(self.suspend_resolution_for_object_choice(
                    meta,
                    object,
                    instruction.player,
                    instruction.candidates,
                ));
            }
            Ok(None) => {}
            Err(error) => return Some(faulted(error)),
        }
        if let Some(candidates) = super::marked_land::cleanup_candidates(self, ability) {
            if candidates.is_empty() {
                return Some(super::marked_land::finish_cleanup(
                    self, meta, object, ability, None,
                ));
            }
            return Some(self.suspend_resolution_for_object_choice(
                meta,
                object,
                ability.controller,
                candidates,
            ));
        }
        if !super::optional_resolution::draw_after_declined_payment(self, ability, definition)
            && let Some((player, candidates)) =
                super::optional_resolution::choice(self, object, ability)
        {
            if candidates.is_empty() {
                return Some(
                    self.resolve_stack_ability_optional_outcome(meta, object, false, None),
                );
            }
            return Some(
                self.suspend_resolution_for_object_choice(meta, object, player, candidates),
            );
        }
        None
    }
    fn resolve_empty_trigger_modes(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        ability: &StackAbilityState,
        definition: &vizier_content_magic::AbilityDefinition,
    ) -> MagicOutcome {
        // The completed optional selection contains no mode, hence no
        // targets or effects. Retire the ability via ordinary finalization
        // without evaluating the catalog's default resolution program.
        if !matches!(
            ability.kind,
            crate::state::StackAbilityKind::Triggered { .. }
                | crate::state::StackAbilityKind::ReflexiveTriggered { .. }
        ) || definition.chooses_modes_on_resolution()
            || definition
                .mode_choice
                .as_ref()
                .is_none_or(|choice| choice.minimum != 0)
            || !ability.choices.modes.is_empty()
        {
            return faulted(EngineFault::InvalidResolutionEffect);
        }
        self.finish_without_modes(meta, object, ability, definition)
    }

    /// Retire a modal ability that has no chosen mode.
    fn finish_without_modes(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        ability: &StackAbilityState,
        definition: &vizier_content_magic::AbilityDefinition,
    ) -> MagicOutcome {
        self.resolve_stack_ability_effects(
            meta,
            object,
            ability,
            definition,
            ResolutionContext {
                applies: false,
                program: None,
                finalize: true,
                choices: StackChoices::default(),
                optional_destruction_choice: OptionalDestructionChoice::NoDecision,
                source_plan: super::payment::ManaSourcePaymentPlan::default(),
                payment_change: Vec::new(),
                progress_change: None,
                zone_change_requests: Vec::new(),
                payment_zone_changes: Vec::new(),
            },
        )
    }

    pub(super) fn finish_stack_ability_reorder(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        mutations: Vec<MagicEventKind>,
        library_edits: Vec<crate::state::LibraryEdit>,
        requests: Vec<ZoneChangeRequest>,
        after: Vec<MagicEventKind>,
    ) -> MagicOutcome {
        commit_stack_ability_effects(
            self,
            meta,
            object,
            StackEffectCommit {
                reveal_grants: Vec::new(),
                finalize: true,
                source_plan: super::payment::ManaSourcePaymentPlan::default(),
                payment_change: Vec::new(),
                mutations,
                after,
                damage: super::prevention::DamageResolution::Complete {
                    damage: None,
                    mutations: Vec::new(),
                },
                draws: Vec::new(),
                random_discards: Vec::new(),
                requests,
                payment_zone_changes: Vec::new(),
                conditional_zone_moves: Vec::new(),
                library_edits,
            },
        )
    }
    pub(super) fn resolve_stack_ability_payment_outcome(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        outcome: ResolutionPaymentOutcome,
        choices: StackChoices,
        source_plan: super::payment::ManaSourcePaymentPlan,
        payment_change: Option<MagicEventKind>,
    ) -> MagicOutcome {
        if outcome == ResolutionPaymentOutcome::Declined
            && let Some(next) = self.continue_optional_payment(object)
        {
            return next;
        }
        self.finish_resolution_payment(
            meta,
            object,
            outcome,
            ResolutionPaymentContext {
                choices,
                source_plan,
                payment_change: payment_change.into_iter().collect(),
                zone_change_requests: Vec::new(),
            },
        )
    }
    fn continue_optional_payment(&mut self, object: ObjectId) -> Option<MagicOutcome> {
        use vizier_content_magic::TriggerPlayer;

        let cursor = self.in_flight.as_ref()?;
        if cursor.subject != super::in_flight::InFlightSubject::ResolutionAbility(object) {
            return None;
        }
        let current = cursor.decision_player;
        let ability = self.rules_query().resolution_ability(object)?.into_owned();
        let definition = self.pack.catalog().ability(ability.definition)?;
        let next = match definition.resolution_payment.as_ref()?.payer {
            TriggerPlayer::AnyPlayer => {
                let first = resolution_trigger_player(
                    self.rules_query(),
                    &ability,
                    TriggerPlayer::ActivePlayer,
                )?;
                let next = self.next_player(current);
                (next != first).then_some(next)?
            }
            TriggerPlayer::FirstWillingOpponent => {
                super::resolution_payment_stage::next_opponent_payer(
                    self.rules_query(),
                    ability.controller,
                    current,
                )?
            }
            TriggerPlayer::AbilityController
            | TriggerPlayer::OpponentOfAbilityController
            | TriggerPlayer::SubjectController
            | TriggerPlayer::ActivePlayer
            | TriggerPlayer::TargetOwner { .. }
            | TriggerPlayer::TargetPlayer { .. }
            | TriggerPlayer::DefendingPlayer
            | TriggerPlayer::EventActor => return None,
        };
        let mut cursor = self.in_flight.take()?;
        cursor.clear_mana_sources();
        cursor.activated_special_mana.clear();
        if let Err(error) = cursor.begin_payment_for_player(next, StackChoices::default()) {
            self.in_flight = Some(cursor);
            return Some(faulted(error));
        }
        self.in_flight = Some(cursor);
        Some(self.pending_payment().map_or_else(
            || faulted(EngineFault::PaymentProjection),
            MagicOutcome::SuspendedPayment,
        ))
    }
    pub(super) fn resolve_stack_ability_linked_exile_mana_outcome(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        chosen: Option<ObjectId>,
    ) -> MagicOutcome {
        let Some(ability) = self
            .rules_query()
            .resolution_ability(object)
            .map(std::borrow::Cow::into_owned)
        else {
            return faulted(EngineFault::StackObject);
        };
        let Some(definition) = self.pack.catalog().ability(ability.definition).cloned() else {
            return faulted(EngineFault::AbilityDefinition);
        };
        let choices = StackChoices {
            ordered_objects: chosen.into_iter().map(ObjectReference::Live).collect(),
            ..StackChoices::default()
        };
        self.resolve_stack_ability_effects(
            meta,
            object,
            &ability,
            &definition,
            ResolutionContext {
                applies: true,
                program: None,
                finalize: true,
                choices,
                optional_destruction_choice: OptionalDestructionChoice::NoDecision,
                source_plan: super::payment::ManaSourcePaymentPlan::default(),
                payment_change: Vec::new(),
                progress_change: None,
                zone_change_requests: Vec::new(),
                payment_zone_changes: Vec::new(),
            },
        )
    }
    pub(super) fn resolve_stack_ability_library_search_outcome(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        chosen: Vec<ObjectId>,
    ) -> MagicOutcome {
        let Some(ability) = self
            .rules_query()
            .resolution_ability(object)
            .map(std::borrow::Cow::into_owned)
        else {
            return faulted(EngineFault::StackObject);
        };
        let Some(definition) = self.pack.catalog().ability(ability.definition).cloned() else {
            return faulted(EngineFault::AbilityDefinition);
        };
        let mut choices = ability.choices.clone();
        choices.ordered_objects = chosen.into_iter().map(ObjectReference::Live).collect();
        self.resolve_stack_ability_effects(
            meta,
            object,
            &ability,
            &definition,
            ResolutionContext {
                applies: true,
                program: None,
                finalize: true,
                choices,
                optional_destruction_choice: OptionalDestructionChoice::NoDecision,
                source_plan: super::payment::ManaSourcePaymentPlan::default(),
                payment_change: Vec::new(),
                progress_change: None,
                zone_change_requests: Vec::new(),
                payment_zone_changes: Vec::new(),
            },
        )
    }

    pub(super) fn resolve_stack_ability_discard_outcome(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        outcome: ResolutionPaymentOutcome,
        zone_change_requests: Vec<ZoneChangeRequest>,
    ) -> MagicOutcome {
        self.finish_resolution_payment(
            meta,
            object,
            outcome,
            ResolutionPaymentContext {
                choices: StackChoices::default(),
                source_plan: super::payment::ManaSourcePaymentPlan::default(),
                payment_change: Vec::new(),
                zone_change_requests,
            },
        )
    }

    pub(super) fn resolve_stack_ability_object_payment_outcome(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        outcome: ResolutionPaymentOutcome,
        choices: StackChoices,
        zone_change_requests: Vec<ZoneChangeRequest>,
    ) -> MagicOutcome {
        let payment_change = super::collect_evidence::event(self.rules_query(), object, outcome);
        self.finish_resolution_payment(
            meta,
            object,
            outcome,
            ResolutionPaymentContext {
                choices,
                source_plan: super::payment::ManaSourcePaymentPlan::default(),
                payment_change: payment_change.into_iter().collect(),
                zone_change_requests,
            },
        )
    }

    fn finish_resolution_payment(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        outcome: ResolutionPaymentOutcome,
        mut context: ResolutionPaymentContext,
    ) -> MagicOutcome {
        let Some(ability) = self
            .rules_query()
            .resolution_ability(object)
            .map(std::borrow::Cow::into_owned)
        else {
            return faulted(EngineFault::StackObject);
        };
        let Some(definition) = self.pack.catalog().ability(ability.definition).cloned() else {
            return faulted(EngineFault::AbilityDefinition);
        };
        let Some(payment) = definition.resolution_payment.as_ref() else {
            return faulted(EngineFault::AbilityDefinition);
        };
        context
            .payment_change
            .extend(super::cumulative_upkeep_act::performed(
                self,
                &ability,
                &definition,
                outcome,
            ));
        if let Some(event) = resolve_or_fault!(super::resolution_reflexive_payment::consequence(
            self,
            &ability,
            &definition,
            outcome
        )) {
            context.payment_change.push(event);
        }
        if outcome == ResolutionPaymentOutcome::Declined
            && super::resolution_opponent_control::upkeep::supports(self.rules_query(), &ability)
        {
            return super::resolution_opponent_control::upkeep::begin(self, meta, object, context);
        }
        if payment.effect_on == outcome
            && let Some(sacrifice) = definition.resolution_sacrifice.clone()
        {
            if super::resolution_sacrifice_prefix::precedes_choice(self.rules_query(), &definition)
            {
                return super::resolution_sacrifice_prefix::begin(
                    self,
                    meta,
                    object,
                    &definition,
                    context,
                );
            }
            return self.begin_resolution_sacrifice(meta, object, &ability, &sacrifice);
        }
        if outcome == ResolutionPaymentOutcome::Declined
            && super::optional_resolution::draw_after_declined_payment(self, &ability, &definition)
            && resolve_or_fault!(resolution_condition_holds(
                self.rules_query(),
                &ability,
                &definition
            ))
            && let Some((player, candidates)) =
                super::optional_resolution::choice(self, object, &ability)
            && !candidates.is_empty()
        {
            return self.suspend_resolution_for_object_choice(meta, object, player, candidates);
        }
        if payment.effect_on == outcome
            && payment.alternate_program.is_none()
            && let Some((program, _)) = self.pack.verified_program(selected_resolution_program(
                &definition,
                &ability,
                &ability.choices,
            ))
            && super::resolution_evaluation::supports_invocation(&definition, program)
            && (super::resolution_evaluation::handles_ability(program)
                || super::miracle::draw::needed(self)
                // A later instruction follows an event that a body
                // replaces (rule 614.6), so each one commits on its own.
                || super::event_body::needs_cursor(self.rules_query(), program))
        {
            match resolution_condition_holds(self.rules_query(), &ability, &definition) {
                Ok(true) => {
                    let meta = self.in_flight.as_ref().map_or(meta, |cursor| cursor.meta);
                    return super::resolution_evaluation::begin_after_payment(
                        self, meta, object, &ability, context,
                    );
                }
                Ok(false) => {}
                Err(error) => return faulted(error),
            }
        }
        // The answers of an order question stay for the plan that is made
        // again (rule 616.1).
        if super::life_replacement::pending(self).is_none() {
            self.in_flight = None;
        }
        let mut resolution = payment::context(payment, outcome, context);
        resolve_or_fault!(resolution_repetition::advance(
            object,
            &ability,
            &definition,
            &mut resolution,
        ));
        self.resolve_stack_ability_effects(meta, object, &ability, &definition, resolution)
    }

    pub(super) fn resolve_stack_ability_sacrifice_outcome(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        outcome: ResolutionSacrificeOutcome,
        request: Option<ZoneChangeRequest>,
    ) -> MagicOutcome {
        let Some(ability) =
            self.state
                .objects()
                .get(object)
                .and_then(|object| match &object.role {
                    ObjectRole::StackAbility(ability) => Some(ability.as_ref().clone()),
                    _ => None,
                })
        else {
            return faulted(EngineFault::StackObject);
        };
        let Some(definition) = self.pack.catalog().ability(ability.definition).cloned() else {
            return faulted(EngineFault::AbilityDefinition);
        };
        let Some(sacrifice) = definition.resolution_sacrifice.as_ref() else {
            return faulted(EngineFault::AbilityDefinition);
        };
        let mut context = payment::sacrifice_context(sacrifice, outcome, request);
        context.applies &=
            !super::resolution_sacrifice_prefix::precedes_choice(self.rules_query(), &definition);
        if super::exploit::is_ability(self, &definition) {
            context.zone_change_requests.clear();
        }
        resolve_or_fault!(resolution_repetition::advance(
            object,
            &ability,
            &definition,
            &mut context,
        ));
        self.resolve_stack_ability_effects(meta, object, &ability, &definition, context)
    }

    pub(super) fn resolve_stack_ability_optional_outcome(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        accepted: bool,
        continued: Option<&super::in_flight::InFlightAction>,
    ) -> MagicOutcome {
        let Some(ability) =
            self.state
                .objects()
                .get(object)
                .and_then(|object| match &object.role {
                    ObjectRole::StackAbility(ability) => Some(ability.as_ref().clone()),
                    _ => None,
                })
        else {
            return faulted(EngineFault::StackObject);
        };
        let Some(definition) = self.pack.catalog().ability(ability.definition).cloned() else {
            return faulted(EngineFault::AbilityDefinition);
        };
        if super::optional_resolution::choice(self, object, &ability).is_none() {
            return faulted(EngineFault::AbilityDefinition);
        }
        if accepted
            && let Some(outcome) =
                super::library_search::begin_accepted(self, meta, object, &ability, continued)
        {
            return outcome;
        }
        if accepted
            && super::resolution_object_choice::selects_from_library(&definition)
            && let Some((player, candidates, _)) =
                super::resolution_object_choice::choice(self, &ability, &definition)
        {
            if candidates.is_empty() {
                return self.resolve_stack_ability_object_choice_outcome(
                    meta,
                    object,
                    StackChoices::default(),
                );
            }
            if let Some(continued) = continued {
                self.in_flight = Some(continued.clone());
            }
            return self.suspend_resolution_for_object_choice(meta, object, player, candidates);
        }
        if accepted
            && let Some(outcome) = super::resolution_evaluation::begin(self, meta, object, &ability)
        {
            return outcome;
        }
        self.resolve_stack_ability_effects(
            meta,
            object,
            &ability,
            &definition,
            ResolutionContext {
                applies: accepted,
                program: None,
                finalize: true,
                choices: StackChoices::default(),
                optional_destruction_choice: OptionalDestructionChoice::NoDecision,
                source_plan: super::payment::ManaSourcePaymentPlan::default(),
                payment_change: Vec::new(),
                progress_change: None,
                zone_change_requests: Vec::new(),
                payment_zone_changes: Vec::new(),
            },
        )
    }

    pub(super) fn resolve_stack_ability_optional_destruction(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        chosen: Option<ObjectId>,
    ) -> MagicOutcome {
        let Some(ability) =
            self.state
                .objects()
                .get(object)
                .and_then(|object| match &object.role {
                    ObjectRole::StackAbility(ability) => Some(ability.as_ref().clone()),
                    _ => None,
                })
        else {
            return faulted(EngineFault::StackObject);
        };
        let Some(definition) = self.pack.catalog().ability(ability.definition).cloned() else {
            return faulted(EngineFault::AbilityDefinition);
        };
        if super::optional_destruction::choice(self, &ability).is_none() {
            return faulted(EngineFault::AbilityDefinition);
        }
        self.resolve_stack_ability_effects(
            meta,
            object,
            &ability,
            &definition,
            ResolutionContext {
                applies: true,
                program: None,
                finalize: true,
                choices: StackChoices::default(),
                optional_destruction_choice: OptionalDestructionChoice::Decided(chosen),
                source_plan: super::payment::ManaSourcePaymentPlan::default(),
                payment_change: Vec::new(),
                progress_change: None,
                zone_change_requests: Vec::new(),
                payment_zone_changes: Vec::new(),
            },
        )
    }

    fn resolve_stack_ability_effects(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        ability: &StackAbilityState,
        definition: &AbilityDefinition,
        mut context: ResolutionContext,
    ) -> MagicOutcome {
        let reference = resolve_or_fault!(
            self.rules_query()
                .resolution_reference(object)
                .ok_or(EngineFault::StackObject)
        );
        context.applies = context.applies
            && resolve_or_fault!(resolution_condition_holds(
                self.rules_query(),
                ability,
                definition
            ));
        if let Some(outcome) = payment::attacking_entry_after_decision(
            self, meta, object, ability, definition, &context,
        ) {
            return outcome;
        }
        if let Some(outcome) = resolve_or_fault!(payment::chosen_discard_after_sacrifice(
            self, meta, object, ability, definition, &context,
        )) {
            return outcome;
        }
        let preview = resolve_or_fault!(plan::payment_preview(
            self,
            meta,
            object,
            &mut context,
            definition,
        ));
        if let Some(state) = preview {
            // A copy chooses its new targets after the payment.
            if context.applies
                && context.program.is_none()
                && context.zone_change_requests.is_empty()
                && context.progress_change.is_none()
                && context.source_plan.random_discards.is_empty()
                && let Some(outcome) = super::copy_spell::resolve_paid_ability(
                    self,
                    meta,
                    object,
                    state.clone(),
                    resolve_or_fault!(plan::payment_plan(self, object, &context)),
                )
            {
                return outcome;
            }
            let prepared = self.query_staged_state(state, |engine| {
                let ability = engine
                    .rules_query()
                    .resolution_ability(object)
                    .ok_or(EngineFault::StackObject)?;
                let reference = engine
                    .rules_query()
                    .resolution_reference(object)
                    .ok_or(EngineFault::StackObject)?;
                let effects = engine.evaluate_ability_effects(&ability, definition, &context)?;
                let commit = engine.plan_ability_effects(&reference, &ability, context, effects)?;
                Ok(commit)
            });
            let commit = resolve_or_fault!(prepared);
            return commit_stack_ability_effects(self, meta, object, commit);
        }
        crate::game::analysis::fault_capture::note_subject(|| {
            let source = match ability.source {
                crate::state::ObjectReference::Live(object) => self
                    .rules_query()
                    .card_definition(object)
                    .and_then(|id| self.pack.name_for_definition(id))
                    .unwrap_or("live object with no card"),
                crate::state::ObjectReference::LastKnown(_) => "last-known information",
            };
            // The printed card the ability belongs to, which a departed
            // source no longer names.
            let printed = match definition.owner {
                vizier_content_magic::AbilityOwner::Face(face) => self
                    .pack
                    .catalog()
                    .face(face)
                    .and_then(|face| self.pack.name_for_definition(face.card))
                    .unwrap_or("unknown face"),
                vizier_content_magic::AbilityOwner::Token(_) => "token",
            };
            format!(
                "{printed} :: {:?} ability, source {source}, ordinal {}",
                ability.kind, definition.ordinal
            )
        });
        let effects =
            resolve_or_fault!(self.evaluate_ability_effects(ability, definition, &context));
        if let Some(outcome) =
            super::return_attachments::resolve(self, meta, object, ability, &effects.effects)
        {
            return outcome;
        }
        if let Some(outcome) =
            super::copy_spell::resolve_ability(self, meta, object, ability, &effects.effects)
        {
            return outcome;
        }
        if let Some(outcome) = super::target_reassignment::resolve_ability(
            self,
            meta,
            object,
            ability,
            definition,
            &effects.effects,
        ) {
            return outcome;
        }
        if let Some(outcome) =
            super::text_word_choice::begin_ability(self, meta, object, ability, &effects.effects)
        {
            return outcome;
        }
        if let Some(outcome) = super::draw_choose_cards_pay_life::resolve_if_matching(
            self,
            meta,
            object,
            ability,
            &effects.effects,
        ) {
            return outcome;
        }
        if let Some(outcome) =
            super::chosen_hand_discard::begin_ability(self, meta, object, &effects.effects)
        {
            return outcome;
        }
        if let Some(outcome) =
            resolve_standalone_trigger_effect(self, meta, object, ability, &effects.effects)
        {
            return outcome;
        }
        let commit =
            resolve_or_fault!(self.plan_ability_effects(&reference, ability, context, effects));
        commit_stack_ability_effects(self, meta, object, commit)
    }
}

pub(super) fn ability_text_word_choice(
    engine: &MagicEngine,
    ability: &StackAbilityState,
) -> Option<(ObjectId, vizier_content_magic::TextWordDomain, bool)> {
    let definition = engine.pack.catalog().ability(ability.definition)?;
    let context = ResolutionContext {
        applies: true,
        program: None,
        finalize: true,
        choices: StackChoices::default(),
        optional_destruction_choice: OptionalDestructionChoice::NoDecision,
        source_plan: super::payment::ManaSourcePaymentPlan::default(),
        payment_change: Vec::new(),
        progress_change: None,
        zone_change_requests: Vec::new(),
        payment_zone_changes: Vec::new(),
    };
    let effects = engine
        .evaluate_ability_effects(ability, definition, &context)
        .ok()?
        .effects;
    match effects.first()? {
        ProgramEffect::ChangeTextWords {
            target: TargetRef::Object(target),
            domain,
            until_end_of_turn,
        } => Some((*target, *domain, *until_end_of_turn)),
        _ => None,
    }
}

pub(super) fn finish_text_word_choice_ability(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    target: ObjectId,
    substitution: crate::state::TextWordSubstitution,
) -> MagicOutcome {
    let reference = resolve_or_fault!(
        engine
            .rules_query()
            .resolution_reference(object)
            .ok_or(EngineFault::StackObject)
    );
    let ability = resolve_or_fault!(
        engine
            .rules_query()
            .resolution_ability(object)
            .ok_or(EngineFault::StackObject)
    );
    let ability = ability.into_owned();
    let definition = resolve_or_fault!(
        engine
            .pack
            .catalog()
            .ability(ability.definition)
            .ok_or(EngineFault::AbilityDefinition)
    );
    let context = ResolutionContext {
        applies: true,
        program: None,
        finalize: true,
        choices: StackChoices::default(),
        optional_destruction_choice: OptionalDestructionChoice::NoDecision,
        source_plan: super::payment::ManaSourcePaymentPlan::default(),
        payment_change: Vec::new(),
        progress_change: None,
        zone_change_requests: Vec::new(),
        payment_zone_changes: Vec::new(),
    };
    let EvaluatedEffects {
        mut effects,
        random_mutations,
    } = resolve_or_fault!(engine.evaluate_ability_effects(&ability, definition, &context));
    let Some(ProgramEffect::ChangeTextWords {
        target: TargetRef::Object(effect_target),
        until_end_of_turn,
        ..
    }) = effects.first()
    else {
        return faulted(EngineFault::InvalidResolutionEffect);
    };
    let until_end_of_turn = *until_end_of_turn;
    if *effect_target != target {
        return faulted(EngineFault::InvalidResolutionEffect);
    }
    effects.remove(0);
    let created = resolve_or_fault!(super::effect_creation::created_effect_count(
        engine.rules_query(),
        &effects,
    ));
    let total = resolve_or_fault!(created.checked_add(1).ok_or(EngineFault::EffectIdentity));
    let effect_ids = resolve_or_fault!(
        engine
            .state
            .effects()
            .next_ids_with_limit(total, super::MAXIMUM_LIVE_ARENA_ENTRIES)
            .map_err(|_| EngineFault::EffectIdentity)
    );
    let Some(effect_id) = effect_ids.last().copied() else {
        return faulted(EngineFault::EffectIdentity);
    };
    let commit = resolve_or_fault!(engine.plan_ability_effects(
        &reference,
        &ability,
        context,
        EvaluatedEffects {
            effects,
            random_mutations,
        },
    ));
    let Ok(mut plan) = stack_effect_boundary_plan(engine, &reference, commit) else {
        return faulted(EngineFault::InvalidResolutionEffect);
    };
    let insertion = plan.before.len();
    plan.before.insert(
        insertion,
        super::text_word_choice::text_substitution_effect(
            engine,
            effect_id,
            object,
            ability.controller,
            selected_resolution_program(definition, &ability, &ability.choices),
            target,
            (substitution, until_end_of_turn),
        ),
    );
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(reference),
        plan,
        engine.priority_starter(),
    )
}

struct ChosenDestructionOutputs<'a> {
    mutations: &'a mut Vec<MagicEventKind>,
    requests: &'a mut Vec<ZoneChangeRequest>,
}

fn push_copy_mutation(
    game: &MagicEngine,
    ability: &StackAbilityState,
    effect: ProgramEffect,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let ProgramEffect::BecomeCopyOfTarget {
        target,
        copy_colors,
        retain_source_ability,
    } = effect
    else {
        unreachable!("copy dispatch only accepts copy effects");
    };
    super::recopy::push_mutation(
        game,
        ability,
        &target,
        copy_colors,
        retain_source_ability,
        mutations,
    )
}

fn push_chosen_destruction(
    game: &MagicEngine,
    candidates: &[ObjectReference],
    regeneration_allowed: bool,
    optional: bool,
    choice: OptionalDestructionChoice,
    repeated: bool,
    outputs: &mut ChosenDestructionOutputs<'_>,
) -> Result<(), EngineFault> {
    let chosen = match choice {
        OptionalDestructionChoice::NoDecision => {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        OptionalDestructionChoice::Decided(None) => {
            if optional || candidates.is_empty() {
                return Ok(());
            }
            return Err(EngineFault::InvalidResolutionEffect);
        }
        OptionalDestructionChoice::Decided(Some(chosen)) => chosen,
    };
    if !candidates.contains(&ObjectReference::Live(chosen)) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    if !repeated {
        let mut destruction = game.destruction_plan(
            super::evaluator::DestroySelection::Target(TargetRef::Object(chosen)),
            regeneration_allowed,
        )?;
        outputs.mutations.append(&mut destruction.mutations);
        outputs.requests.append(&mut destruction.requests);
    }
    Ok(())
}

fn repeated_optional_destruction(
    effects: &[ProgramEffect],
    choice: OptionalDestructionChoice,
) -> bool {
    let OptionalDestructionChoice::Decided(Some(chosen)) = choice else {
        return false;
    };
    let regeneration_allowed = effects.iter().find_map(|effect| match effect {
        ProgramEffect::ChooseAndDestroyOneObject {
            regeneration_allowed,
            ..
        } => Some(*regeneration_allowed),
        _ => None,
    });
    regeneration_allowed.is_some_and(|regeneration_allowed| {
        effects
            .iter()
            .any(|effect| special_resolution::destroys_object(effect, chosen, regeneration_allowed))
    })
}

include!("triggers_random_outcomes.rs");

fn resolve_standalone_trigger_effect(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &StackAbilityState,
    effects: &[ProgramEffect],
) -> Option<MagicOutcome> {
    if let Some(outcome) =
        special_resolution::resolve_casting(engine, meta, object, ability, effects)
    {
        return Some(outcome);
    }
    if matches!(effects, [ProgramEffect::CoreAction(_)])
        && let Some(outcome) = super::cloak_pile::resolve(engine, meta, object, effects)
    {
        return Some(outcome);
    }
    match effects {
        [
            ProgramEffect::CoreAction(CoreActionEffect::Hideaway {
                kind: vizier_rules::HideawayProcedureKind::ReturnToHand,
                ..
            }),
        ] => Some(super::library_top_reorder::hideaway::return_card(
            engine, meta, object, ability,
        )),
        effects if super::library_top_reorder::handles(effects) => Some(
            super::library_top_reorder::resolve_ability(engine, meta, object, ability, effects),
        ),
        [
            ProgramEffect::DamageWithResult {
                target,
                amount,
                result: damage_result,
            },
            ProgramEffect::SetObjectTappedIfDamageDealtToTarget {
                object: source,
                result: tap_result,
                target: conditional_target,
                tapped,
            },
        ] if damage_result == tap_result && target == conditional_target => {
            Some(super::damage_result_tap::resolve(
                engine,
                meta,
                object,
                ability,
                &super::damage_result_tap::Request {
                    target,
                    amount: *amount,
                    object: source,
                    tapped: *tapped,
                },
            ))
        }
        effects if super::attached_object_return::handles(effects) => Some(
            super::attached_object_return::resolve_effects(engine, meta, object, ability, effects),
        ),
        [
            ProgramEffect::ChooseTappedState {
                target: TargetRef::Object(target),
            },
        ] => Some(engine.suspend_resolution_for_tap_state_choice(
            meta,
            object,
            ability.controller,
            *target,
        )),
        [
            ProgramEffect::AttachTargetToTarget {
                attachment: aura,
                target,
            },
        ] => Some(super::attach_object::resolve(
            engine,
            meta,
            object,
            ability.source.clone(),
            aura,
            target,
        )),
        [ProgramEffect::ReversibleAuraForm { target }] => {
            Some(super::licid::resolve(engine, meta, object, ability, target))
        }
        [ProgramEffect::DetachSource] => Some(super::reconfigure::resolve_detach(
            engine,
            meta,
            object,
            ability.source.clone(),
        )),
        [ProgramEffect::DetachAttachedObject] => Some(super::attached_object_detach::resolve(
            engine, meta, object, ability,
        )),
        [ProgramEffect::AttachSourceToTarget { target }] => {
            Some(super::attach_object::resolve_source(
                engine,
                meta,
                object,
                ability.source.clone(),
                target,
            ))
        }
        [ProgramEffect::MayCastCreatureCardFaceDown { player, maximum }] => Some(
            super::face_down_cast::resolve(engine, meta, object, ability, *player, *maximum),
        ),
        [ProgramEffect::ReassignBlocksBetweenAttackers { first, second }] => {
            Some(engine.resolve_blocks_between_attackers(meta, object, ability, first, second))
        }
        _ if super::library_top_exile::handles(effects) => Some(
            super::library_top_exile::resolve_ability(engine, meta, object, ability, effects),
        ),
        [ProgramEffect::CoreAction(CoreActionEffect::SearchRegion { .. })]
            if super::target_hand_search::handles(engine.rules_query(), effects) =>
        {
            Some(super::target_hand_search::resolve_ability(
                engine, meta, object, effects,
            ))
        }
        [ProgramEffect::DamageEachPlayerUnlessPays { players, .. }] => Some(
            each_player_damage_payment::begin(engine, meta, object, players),
        ),
        [
            ProgramEffect::CombatTargetPayment {
                targets,
                full_payment,
                partial_payment,
                unpaid_blockers_gain_first_strike,
                color,
                ..
            },
        ] if matches!(ability.kind, StackAbilityKind::Activated)
            && super::combat_target_payment::supports_ability_payment(
                *full_payment,
                *partial_payment,
                *unpaid_blockers_gain_first_strike,
                *color,
            ) =>
        {
            Some(super::combat_target_payment::begin_ability(
                engine,
                meta,
                object,
                targets,
                *full_payment,
            ))
        }
        [
            ProgramEffect::AttachedObjectDestructionPayment {
                target,
                mana_amount,
                life_amount,
            },
        ] => Some(destroy_unless_paid::begin(
            engine,
            meta,
            object,
            target,
            *mana_amount,
            *life_amount,
        )),
        [
            ProgramEffect::CounterTargetUnlessControllerPays { .. }
            | ProgramEffect::CounterTargetUnlessControllerPaysAlternatives { .. },
        ] => super::counter_unless_paid::begin_for_resolution_ability_effects(
            engine, meta, object, effects,
        ),
        _ => None,
    }
}

fn next_effect_ids(
    engine: &MagicEngine,
    effects: &[ProgramEffect],
) -> Result<std::vec::IntoIter<EffectId>, EngineFault> {
    let count = super::effect_creation::created_effect_count(engine, effects)?;
    engine
        .state
        .effects()
        .next_ids_with_limit(count, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map(Vec::into_iter)
        .map_err(|_| EngineFault::EffectIdentity)
}

fn marked_land_mutations(
    engine: &MagicEngine,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    effect: ProgramEffect,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    match effect {
        ProgramEffect::MarkLandWithCounterType {
            target,
            counter_kind,
            land_type,
        } => super::marked_land::mark_mutations(
            engine,
            effect_ids,
            ability,
            &target,
            counter_kind,
            land_type,
        ),
        ProgramEffect::ArmCounterCleanup { counter_kind } => {
            super::marked_land::arm_mutations(engine, effect_ids, ability, counter_kind)
        }
        _ => unreachable!("marked-land effect"),
    }
}

pub(super) struct StackEffectCommit {
    pub(super) reveal_grants: Vec<Vec<MagicEventKind>>,
    pub(super) finalize: bool,
    pub(super) source_plan: super::payment::ManaSourcePaymentPlan,
    pub(super) payment_change: Vec<MagicEventKind>,
    pub(super) mutations: Vec<MagicEventKind>,
    pub(super) after: Vec<MagicEventKind>,
    pub(super) damage: super::prevention::DamageResolution,
    pub(super) draws: Vec<super::draw::DrawInstruction>,
    pub(super) random_discards: Vec<super::random_discard::RandomDiscardInstruction>,
    pub(super) requests: Vec<ZoneChangeRequest>,
    pub(super) payment_zone_changes: Vec<ZoneChangeRequest>,
    pub(super) conditional_zone_moves: Vec<super::command::ConditionalZoneMovePlan>,
    pub(super) library_edits: Vec<crate::state::LibraryEdit>,
}

pub(super) fn commit_stack_ability_effects(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    commit: StackEffectCommit,
) -> MagicOutcome {
    let reference = resolve_or_fault!(
        engine
            .rules_query()
            .resolution_reference(object)
            .ok_or(EngineFault::StackObject)
    );
    let plan = match stack_effect_boundary_plan(engine, &reference, commit) {
        Ok(plan) => plan,
        Err(choice) => {
            return engine.suspend_damage_order(
                meta,
                super::in_flight::InFlightSubject::ResolutionAbility(object),
                &choice,
            );
        }
    };
    if matches!(
        engine.in_flight.as_ref().map(|in_flight| &in_flight.stage),
        Some(super::in_flight::InFlightStage::DamageOrder { .. })
    ) {
        engine.in_flight = None;
    }
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(reference),
        plan,
        engine.priority_starter(),
    )
}
include!("triggers_object_choice_finish.rs");
include!("triggers_boundary_plan.rs");
#[derive(Debug, Clone)]
pub(super) struct ObservedTrigger {
    pub(super) address: crate::state::FlowAddress,
    pub(super) ability: AbilityDefinition,
    pub(super) source: ObjectReference,
    pub(super) controller: PlayerId,
    pub(super) caused_by: EventSeq,
    pub(super) captured: Vec<TypedValue>,
}
#[path = "triggers_created.rs"]
mod created;
#[path = "triggers_zone.rs"]
mod zone;
pub(super) use created::collect_created_triggers;
pub(super) use created::collect_face_triggers;
#[path = "triggers_departure_limits.rs"]
mod departure_limits;
pub(super) use departure_limits::DepartureLimits;
pub(super) use zone::collect_zone_triggers;

#[path = "trigger_materialization.rs"]
mod materialization;
pub(super) use materialization::{enqueue_triggers, trigger_object};

#[cfg(test)]
#[path = "triggers_tests.rs"]
mod tests;
