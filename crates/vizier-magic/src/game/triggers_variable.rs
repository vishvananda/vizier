use super::{
    EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, ObjectId, OptionalDestructionChoice,
    ResolutionContext, StackChoices, faulted,
};

impl MagicEngine {
    pub(in crate::game) fn finish_resolution_effect_variable(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        choices: StackChoices,
    ) -> MagicOutcome {
        let suspended = self.in_flight.take();
        if suspended.as_ref().is_none_or(|in_flight| {
            !in_flight.matches_resume_meta(meta)
                || in_flight.subject
                    != super::super::in_flight::InFlightSubject::ResolutionAbility(object)
        }) {
            self.in_flight = suspended;
            return faulted(EngineFault::InvalidInFlightVariables);
        }
        let Ok(Some(variable)) = self.resolution_effect_variable(object) else {
            self.in_flight = suspended;
            return faulted(EngineFault::InvalidInFlightVariables);
        };
        if choices.variables.len() != 1
            || choices
                .variables
                .get(&variable.id)
                .is_none_or(|value| !variable.contains(*value))
        {
            self.in_flight = suspended;
            return faulted(EngineFault::InvalidInFlightVariables);
        }
        let Some(ability) = self
            .rules_query()
            .resolution_ability(object)
            .map(std::borrow::Cow::into_owned)
        else {
            self.in_flight = suspended;
            return faulted(EngineFault::StackObject);
        };
        let Some(definition) = self.pack.catalog().ability(ability.definition).cloned() else {
            self.in_flight = suspended;
            return faulted(EngineFault::AbilityDefinition);
        };
        let outcome = if super::super::resolution_resource_payment::has_number_payment(
            self.rules_query(),
            object,
        ) {
            super::super::resolution_resource_payment::finish_with_choices(
                self, meta, object, true, choices,
            )
        } else {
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
                    source_plan: super::super::payment::ManaSourcePaymentPlan::default(),
                    payment_change: Vec::new(),
                    progress_change: None,
                    zone_change_requests: Vec::new(),
                    payment_zone_changes: Vec::new(),
                },
            )
        };
        if !outcome.accepted_boundary() {
            self.in_flight = suspended;
        }
        outcome
    }

    pub(in crate::game) fn decline_resolution_effect_variable(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
    ) -> MagicOutcome {
        let suspended = self.in_flight.take();
        if suspended.as_ref().is_none_or(|in_flight| {
            !in_flight.matches_resume_meta(meta)
                || in_flight.subject
                    != super::super::in_flight::InFlightSubject::ResolutionAbility(object)
        }) {
            self.in_flight = suspended;
            return faulted(EngineFault::InvalidInFlightVariables);
        }
        if super::super::chosen_life_payment::is_payment(self.rules_query(), object)
            && !super::super::chosen_life_payment::can_decline(self.rules_query(), object)
        {
            self.in_flight = suspended;
            return faulted(EngineFault::InvalidInFlightVariables);
        }
        // Not paying an offered amount is not paying zero (rule 118.12).
        if super::super::resolution_payment_stage::offers_any_amount(self.rules_query(), object) {
            return self.resolve_stack_ability_payment_outcome(
                meta,
                object,
                vizier_content_magic::ResolutionPaymentOutcome::Declined,
                StackChoices::default(),
                super::super::payment::ManaSourcePaymentPlan::default(),
                None,
            );
        }
        let resource_payment = super::super::resolution_resource_payment::has_number_payment(
            self.rules_query(),
            object,
        );
        if !resource_payment
            && !matches!(self.resolution_stored_integer_choice(object), Ok(Some(choice)) if choice.optional)
        {
            self.in_flight = suspended;
            return faulted(EngineFault::InvalidInFlightVariables);
        }
        let Some(ability) = self
            .rules_query()
            .resolution_ability(object)
            .map(std::borrow::Cow::into_owned)
        else {
            self.in_flight = suspended;
            return faulted(EngineFault::StackObject);
        };
        let Some(definition) = self.pack.catalog().ability(ability.definition).cloned() else {
            self.in_flight = suspended;
            return faulted(EngineFault::AbilityDefinition);
        };
        let outcome = if resource_payment {
            super::super::resolution_resource_payment::finish_with_choices(
                self,
                meta,
                object,
                false,
                StackChoices::default(),
            )
        } else {
            self.resolve_stack_ability_effects(
                meta,
                object,
                &ability,
                &definition,
                ResolutionContext {
                    applies: false,
                    program: None,
                    finalize: true,
                    choices: StackChoices::default(),
                    optional_destruction_choice: OptionalDestructionChoice::NoDecision,
                    source_plan: super::super::payment::ManaSourcePaymentPlan::default(),
                    payment_change: Vec::new(),
                    progress_change: None,
                    zone_change_requests: Vec::new(),
                    payment_zone_changes: Vec::new(),
                },
            )
        };
        if !outcome.accepted_boundary() {
            self.in_flight = suspended;
        }
        outcome
    }
}
