use super::super as game;
use super::{
    EngineFault, EvaluatedEffects, MagicCommandMeta, MagicEngine, MagicOutcome, ObjectId,
    ObjectReference, OptionalDestructionChoice, ProgramEffect, ResolutionContext, RulesSource,
    commit_stack_ability_effects, faulted, stack_effect_boundary_plan,
};
use game::command::{ResolutionAnswers, ResolutionDecision};
use game::evaluator::{RuntimeValue, evaluate_verified};
use game::query::AbilityTargetQueries;

pub(crate) fn choose_activated_resolution_mode(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    selections: &[crate::state::ModeId],
) -> Option<MagicOutcome> {
    let query = engine.rules_query();
    let mut ability = query.resolution_ability(object)?.into_owned();
    let definition = engine.pack.catalog().ability(ability.definition)?;
    if !definition.chooses_modes_on_resolution() {
        return None;
    }
    let definition = definition.clone();
    let [selected] = selections else {
        return Some(game::command::rejected(
            game::CommandRejection::IllegalModeDecision,
        ));
    };
    let selected = definition.mode_choice.as_ref().and_then(|choice| {
        choice
            .modes
            .iter()
            .find(|mode| mode.ordinal == selected.0)
            .map(|mode| mode.program)
    });
    let Some(program) = selected else {
        return Some(game::command::rejected(
            game::CommandRejection::IllegalModeDecision,
        ));
    };
    let Some(reference) = query.resolution_reference(object) else {
        return Some(faulted(EngineFault::StackObject));
    };
    ability.choices.modes = selections.to_vec();
    ability.program = program;
    let context = ResolutionContext {
        applies: !super::targets::all_selected_targets_illegal(query, &ability, &definition),
        program: Some(program),
        finalize: true,
        choices: ability.choices.clone(),
        optional_destruction_choice: OptionalDestructionChoice::NoDecision,
        source_plan: game::payment::ManaSourcePaymentPlan::default(),
        payment_change: Vec::new(),
        progress_change: None,
        zone_change_requests: Vec::new(),
        payment_zone_changes: Vec::new(),
    };
    let mut evaluated = match engine.evaluate_ability_effects(&ability, &definition, &context) {
        Ok(evaluated) => evaluated,
        Err(error) => return Some(faulted(error)),
    };
    for effect in &mut evaluated.effects {
        if let ProgramEffect::CreateContinuousEffect { resolution, .. }
        | ProgramEffect::EntryContinuousEffect { resolution, .. }
        | ProgramEffect::AttachmentContinuousEffect { resolution, .. } = effect
        {
            *resolution = Some(program);
        }
    }
    let commit = match engine.plan_ability_effects(&reference, &ability, context, evaluated) {
        Ok(commit) => commit,
        Err(error) => return Some(faulted(error)),
    };
    let suspended = engine.in_flight.take();
    let outcome = commit_stack_ability_effects(engine, meta, object, commit);
    if !outcome.accepted_payment_boundary() {
        engine.in_flight = suspended;
    }
    Some(outcome)
}

pub(crate) fn resolution_ability_effects(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<Vec<ProgramEffect>, EngineFault> {
    let ability = engine
        .rules_query()
        .resolution_ability(object)
        .ok_or(EngineFault::StackObject)?
        .into_owned();
    let Some(definition) = engine.pack.catalog().ability(ability.definition) else {
        let (program, verification) = engine
            .pack
            .verified_program(ability.program)
            .ok_or(EngineFault::AbilityProgram)?;
        let parameters = program
            .parameters
            .iter()
            .map(|parameter| match parameter.value_type {
                vizier_rules::ValueType::Ability => Some(RuntimeValue::Ability(ability.definition)),
                vizier_rules::ValueType::Player => Some(RuntimeValue::Player(ability.controller)),
                vizier_rules::ValueType::Target => match ability.source {
                    ObjectReference::Live(source) => Some(RuntimeValue::Target(
                        crate::state::TargetRef::Object(source),
                    )),
                    ObjectReference::LastKnown(_) => None,
                },
                _ => None,
            })
            .collect::<Option<Vec<_>>>()
            .ok_or(EngineFault::ProgramEvaluation)?;
        let queries = AbilityTargetQueries {
            observation: crate::game::query::TargetObservation::from_damage(&ability.captured),
            query: engine.rules_query(),
            ability: ability.definition,
            groups: &[],
            choices: &ability.choices,
            source_controller: ability.controller,
            source: ability.source.clone(),
            variables: Some(&ability.choices.variables),
            settled: None,
        };
        return evaluate_verified(
            &queries,
            engine.pack.ruleset(),
            program,
            verification,
            parameters,
        )
        .map_err(|_| EngineFault::ProgramEvaluation);
    };
    let context = ResolutionContext {
        applies: true,
        program: None,
        finalize: true,
        choices: ability.choices.clone(),
        optional_destruction_choice: OptionalDestructionChoice::NoDecision,
        source_plan: game::payment::ManaSourcePaymentPlan::default(),
        payment_change: Vec::new(),
        progress_change: None,
        zone_change_requests: Vec::new(),
        payment_zone_changes: Vec::new(),
    };
    Ok(engine
        .evaluate_ability_effects(&ability, definition, &context)?
        .effects)
}

pub(crate) fn finish_resolution_ability_effects(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    effects: Vec<ProgramEffect>,
) -> MagicOutcome {
    let ability = match engine.rules_query().resolution_ability(object) {
        Some(ability) => ability.into_owned(),
        None => return faulted(EngineFault::StackObject),
    };
    let Some(reference) = engine.rules_query().resolution_reference(object) else {
        return faulted(EngineFault::StackObject);
    };
    let context = ResolutionContext {
        applies: true,
        program: None,
        finalize: true,
        choices: ability.choices.clone(),
        optional_destruction_choice: OptionalDestructionChoice::NoDecision,
        source_plan: game::payment::ManaSourcePaymentPlan::default(),
        payment_change: Vec::new(),
        progress_change: None,
        zone_change_requests: Vec::new(),
        payment_zone_changes: Vec::new(),
    };
    let commit = match engine.plan_ability_effects(
        &reference,
        &ability,
        context,
        EvaluatedEffects {
            effects,
            random_mutations: Vec::new(),
        },
    ) {
        Ok(commit) => commit,
        Err(error) => return faulted(error),
    };
    commit_stack_ability_effects(engine, meta, object, commit)
}

pub(crate) fn continue_attacker_ability_payment(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    payment: game::combat_target_payment::AbilityAttackerPayment,
) -> MagicOutcome {
    let suspended = payment.suspended.clone();
    let outcome = apply_attacker_ability_payment(engine, meta, payment);
    if !outcome.accepted_payment_boundary() {
        engine.in_flight = Some(suspended);
    }
    outcome
}

fn apply_attacker_ability_payment(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    payment: game::combat_target_payment::AbilityAttackerPayment,
) -> MagicOutcome {
    use game::combat_target_payment::{AbilityAttackerPayment, continue_empty_offer, order};
    let AbilityAttackerPayment {
        object,
        context: mut payment,
        declined,
        source_plan,
        payment_change,
        suspended,
    } = payment;
    if declined {
        payment.record_decline();
    }
    let ability = match engine.rules_query().resolution_ability(object) {
        Some(ability) => ability.into_owned(),
        None => return faulted(EngineFault::StackObject),
    };
    let Some(reference) = engine.rules_query().resolution_reference(object) else {
        return faulted(EngineFault::StackObject);
    };
    let next = if let Some(target) = payment.targets.get(payment.index + 1) {
        let Some(player) = order::controller(engine, target) else {
            return faulted(EngineFault::ProgramEvaluation);
        };
        let Some(choices) = payment.next_ability_choices(&suspended) else {
            return faulted(EngineFault::InvalidInFlightCursor);
        };
        Some((player, choices))
    } else {
        None
    };
    if let Some((player, choices)) = next.as_ref()
        && payment_change.is_none()
        && source_plan.mutations.is_empty()
        && source_plan.zone_change_batches.is_empty()
        && source_plan.mana_activations.is_empty()
    {
        return continue_empty_offer(engine, *player, choices.clone(), &suspended);
    }
    game::mana_damage::retain_cursor(engine, &source_plan.mana_activations, Some(&suspended));
    let context = ResolutionContext {
        applies: true,
        program: None,
        finalize: next.is_none(),
        choices: ability.choices.clone(),
        optional_destruction_choice: OptionalDestructionChoice::NoDecision,
        source_plan,
        payment_change: payment_change.into_iter().collect(),
        progress_change: None,
        zone_change_requests: Vec::new(),
        payment_zone_changes: Vec::new(),
    };
    let effects = if next.is_none() && payment.has_declines() {
        match final_attacker_payment_effects(
            engine,
            meta,
            object,
            ability.controller,
            &payment,
            &context,
        ) {
            Ok(effects) => effects,
            Err(error) => return faulted(error),
        }
    } else {
        Vec::new()
    };
    let commit = match engine.plan_ability_effects(
        &reference,
        &ability,
        context,
        EvaluatedEffects {
            effects,
            random_mutations: Vec::new(),
        },
    ) {
        Ok(commit) => commit,
        Err(error) => return faulted(error),
    };
    let Some((next_player, choices)) = next else {
        return commit_stack_ability_effects(engine, meta, object, commit);
    };
    let Ok(boundary) = stack_effect_boundary_plan(engine, &reference, commit) else {
        return faulted(EngineFault::InvalidResolutionEffect);
    };
    let decision = ResolutionDecision {
        subject: game::in_flight::InFlightSubject::ResolutionAbility(object),
        player: next_player,
        stage: game::in_flight::InFlightStage::Payment(choices),
        mana_abilities: Vec::new(),
        special_mana: Vec::new(),
        evaluation: None,
        answers: ResolutionAnswers::from_cursor(&suspended),
    };
    let outcome = engine.commit_resolution_pause(
        suspended.meta,
        RulesSource::Object(ObjectReference::Live(object)),
        boundary,
        decision,
    );
    let outcome = match outcome {
        MagicOutcome::Committed(_) | MagicOutcome::WorkYield(_) => {
            engine.pending_payment().map_or_else(
                || faulted(EngineFault::PaymentProjection),
                MagicOutcome::SuspendedPayment,
            )
        }
        outcome => outcome,
    };
    if matches!(outcome, MagicOutcome::SuspendedPayment(_)) {
        let revision = engine.state.revision;
        if let Some(cursor) = engine.in_flight.as_mut() {
            cursor.meta.base_revision = revision;
            cursor.refresh_hash();
        }
    }
    outcome
}

/// The ability's second instruction sees combat after the last payment.
fn final_attacker_payment_effects(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    controller: vizier_core::PlayerId,
    payment: &game::combat_target_payment::PaymentContext,
    context: &ResolutionContext,
) -> Result<Vec<ProgramEffect>, EngineFault> {
    if context.source_plan.mutations.is_empty()
        && context.source_plan.zone_change_batches.is_empty()
        && context.source_plan.mana_activations.is_empty()
    {
        return Ok(payment.declined_effects(engine.rules_query(), controller));
    }
    let source = engine
        .rules_query()
        .resolution_reference(object)
        .ok_or(EngineFault::StackObject)?;
    let prefix = super::plan::payment_prefix(
        engine,
        object,
        super::ResolutionPaymentContext {
            choices: context.choices.clone(),
            source_plan: context.source_plan.clone(),
            payment_change: context.payment_change.clone(),
            zone_change_requests: Vec::new(),
        },
    )?;
    let staged = engine.preview_boundary_prefix(meta, RulesSource::Object(source), prefix)?;
    Ok(engine.query_staged_state(staged, |view| {
        payment.declined_effects(view.rules_query(), controller)
    }))
}
