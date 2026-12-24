//! Pure payment consequences, shared by answers and interrupted resolutions.

use crate::state::ObjectReference;
use vizier_content_magic::{ResolutionPaymentDefinition, ResolutionPaymentOutcome};

use super::{
    BoundaryPlan, EngineFault, MagicEngine, OptionalDestructionChoice, ResolutionContext,
    ResolutionPaymentContext, StackChoices, resolution_condition_holds, stack_effect_boundary_plan,
};

pub(super) fn context(
    payment: &ResolutionPaymentDefinition,
    outcome: ResolutionPaymentOutcome,
    payment_context: ResolutionPaymentContext,
) -> ResolutionContext {
    let (applies, program) = if payment.effect_on == outcome {
        (true, None)
    } else if let Some(program) = payment.alternate_program {
        (true, Some(program))
    } else {
        (false, None)
    };
    ResolutionContext {
        applies,
        program,
        finalize: true,
        choices: payment_context.choices,
        optional_destruction_choice: OptionalDestructionChoice::NoDecision,
        source_plan: payment_context.source_plan,
        payment_change: payment_context.payment_change,
        progress_change: None,
        payment_zone_changes: payment_context.zone_change_requests,
        zone_change_requests: Vec::new(),
    }
}

impl MagicEngine {
    pub(in crate::game) fn unavailable_sacrifice_plan(
        &self,
        reference: &ObjectReference,
    ) -> Result<Option<BoundaryPlan>, EngineFault> {
        let ability = resolving_ability(self, reference).ok_or(EngineFault::StackObject)?;
        let definition = self
            .pack
            .catalog()
            .ability(ability.definition)
            .ok_or(EngineFault::AbilityDefinition)?;
        let sacrifice = definition
            .resolution_sacrifice
            .as_ref()
            .ok_or(EngineFault::AbilityDefinition)?;
        let context = sacrifice_context(
            sacrifice,
            vizier_content_magic::ResolutionSacrificeOutcome::Unavailable,
            None,
        );
        let mut context = context;
        context.applies &= !crate::game::resolution_sacrifice_prefix::precedes_choice(
            self.rules_query(),
            definition,
        );
        let object = self
            .rules_query()
            .reference_object(reference)
            .ok_or(EngineFault::StackObject)?
            .id;
        super::resolution_repetition::advance(object, &ability, definition, &mut context)?;
        let effects = self.evaluate_ability_effects(&ability, definition, &context)?;
        let commit = self.plan_ability_effects(reference, &ability, context, effects)?;
        Ok(stack_effect_boundary_plan(self, reference, commit).ok())
    }

    /// Prepare an unpaid resolution after its payer departs. Further decisions
    /// need their own continuation; callers must not fabricate an answer.
    pub(in crate::game) fn declined_resolution_plan(
        &self,
        reference: &ObjectReference,
        choices: StackChoices,
    ) -> Result<Option<BoundaryPlan>, EngineFault> {
        let Some(ability) = resolving_ability(self, reference) else {
            return Ok(None);
        };
        let definition = self
            .pack
            .catalog()
            .ability(ability.definition)
            .ok_or(EngineFault::AbilityDefinition)?;
        let payment = definition
            .resolution_payment
            .as_ref()
            .ok_or(EngineFault::AbilityDefinition)?;
        let mut context = context(
            payment,
            ResolutionPaymentOutcome::Declined,
            ResolutionPaymentContext {
                choices,
                source_plan: crate::game::payment::ManaSourcePaymentPlan::default(),
                payment_change: Vec::new(),
                zone_change_requests: Vec::new(),
            },
        );
        if payment.effect_on == ResolutionPaymentOutcome::Declined
            && let Some(sacrifice) = &definition.resolution_sacrifice
        {
            if !self
                .resolution_sacrifice_candidates(&ability, sacrifice)
                .ok_or(EngineFault::TriggerPlayer)?
                .is_empty()
            {
                return Ok(None);
            }
            context.applies = sacrifice
                .effect_on
                .matches(vizier_content_magic::ResolutionSacrificeOutcome::Unavailable);
        }
        // Departure interrupts the pending payment before any unpaid prefix
        // commits. Run the resolution program if the sacrifice is unavailable.
        context.applies &= resolution_condition_holds(self.rules_query(), &ability, definition)?;
        let object = self
            .rules_query()
            .reference_object(reference)
            .ok_or(EngineFault::StackObject)?
            .id;
        super::resolution_repetition::advance(object, &ability, definition, &mut context)?;
        let effects = self.evaluate_ability_effects(&ability, definition, &context)?;
        let commit = self.plan_ability_effects(reference, &ability, context, effects)?;
        Ok(stack_effect_boundary_plan(self, reference, commit).ok())
    }
}

pub(in crate::game) fn resolving_ability<'a>(
    engine: &'a MagicEngine,
    reference: &ObjectReference,
) -> Option<std::borrow::Cow<'a, crate::state::StackAbilityState>> {
    let query = engine.rules_query();
    let object = query.reference_object(reference)?;
    if query.resolution_reference(object.id).as_ref() != Some(reference) {
        return None;
    }
    query.resolution_ability(object.id)
}

pub(super) fn sacrifice_context(
    sacrifice: &vizier_content_magic::ResolutionSacrificeDefinition,
    outcome: vizier_content_magic::ResolutionSacrificeOutcome,
    request: Option<crate::state::ZoneChangeRequest>,
) -> ResolutionContext {
    let choices = StackChoices {
        ordered_objects: request
            .as_ref()
            .map(|request| ObjectReference::Live(request.object))
            .into_iter()
            .collect(),
        ..StackChoices::default()
    };
    // A source sacrificed as the resolution's payment has departed before
    // the following instructions run, including when it was also their target.
    let stages_source_payment = sacrifice.source_only
        && sacrifice.effect_on == vizier_content_magic::ResolutionSacrificeOutcome::Sacrificed;
    let (zone_change_requests, payment_zone_changes) = if stages_source_payment {
        (Vec::new(), request.into_iter().collect())
    } else {
        (request.into_iter().collect(), Vec::new())
    };
    ResolutionContext {
        applies: sacrifice.effect_on.matches(outcome),
        program: None,
        finalize: true,
        choices,
        optional_destruction_choice: OptionalDestructionChoice::NoDecision,
        source_plan: crate::game::payment::ManaSourcePaymentPlan::default(),
        payment_change: Vec::new(),
        progress_change: None,
        zone_change_requests,
        payment_zone_changes,
    }
}

/// The question of an attacking entry needs the instruction cursor. The result
/// of the earlier decision commits first, then the cursor runs the program.
pub(super) fn attacking_entry_after_decision(
    engine: &mut MagicEngine,
    meta: super::MagicCommandMeta,
    object: super::ObjectId,
    ability: &super::StackAbilityState,
    definition: &super::AbilityDefinition,
    context: &ResolutionContext,
) -> Option<super::MagicOutcome> {
    let runs_program = context.applies
        && context.program.is_none()
        && context.finalize
        && context.progress_change.is_none()
        && match context.optional_destruction_choice {
            OptionalDestructionChoice::NoDecision => true,
            OptionalDestructionChoice::Decided(_) => false,
        };
    if !runs_program {
        return None;
    }
    let id = super::selected_resolution_program(definition, ability, &ability.choices);
    let (program, _) = engine.pack.verified_program(id)?;
    if !crate::game::resolution_evaluation::asks_after_decision(definition, id, program) {
        return None;
    }
    let meta = engine.in_flight.as_ref().map_or(meta, |cursor| cursor.meta);
    let mut zone_change_requests = context.payment_zone_changes.clone();
    zone_change_requests.extend(context.zone_change_requests.iter().cloned());
    Some(crate::game::resolution_evaluation::begin_after_payment(
        engine,
        meta,
        object,
        ability,
        super::ResolutionPaymentContext {
            choices: context.choices.clone(),
            source_plan: context.source_plan.clone(),
            payment_change: context.payment_change.clone(),
            zone_change_requests,
        },
    ))
}

/// Chosen discard owns its pause after sacrifice. The generic effect planner
/// cannot execute that private hand choice while previewing payment mutations.
pub(super) fn chosen_discard_after_sacrifice(
    engine: &mut MagicEngine,
    meta: super::MagicCommandMeta,
    object: super::ObjectId,
    ability: &super::StackAbilityState,
    definition: &super::AbilityDefinition,
    context: &ResolutionContext,
) -> Result<Option<super::MagicOutcome>, EngineFault> {
    if definition.resolution_sacrifice.is_none() || !context.applies {
        return Ok(None);
    }
    let mut requests = context
        .zone_change_requests
        .iter()
        .chain(&context.payment_zone_changes);
    let Some(sacrifice) = requests.next() else {
        return Ok(None);
    };
    if requests.next().is_some() {
        return Ok(None);
    }
    let effects = engine.evaluate_ability_effects(ability, definition, context)?;
    Ok(
        super::super::chosen_hand_discard::begin_ability_after_sacrifice(
            engine,
            meta,
            object,
            definition,
            &effects.effects,
            sacrifice.clone(),
        ),
    )
}
