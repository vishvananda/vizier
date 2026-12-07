//! Route verified staged-request capabilities into live instruction evaluation.

use vizier_core::ObjectId;

use crate::game::command::faulted;
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{MagicEventKind, ModeId, StackAbilityState};

pub(in crate::game) fn begin_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    spell: &crate::state::SpellState,
    definition: &vizier_content_magic::AbilityDefinition,
) -> Option<MagicOutcome> {
    let (program, _) = engine.pack.verified_program(spell.program)?;
    // A single selected discard mode uses the same choice owner as a spell.
    if spell.choices.modes.len() == 1
        && program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::RevealHandDiscardByChooser,
            ))
    {
        return None;
    }
    // A selected inspection is one complete invocation of the library choice
    // continuation. The general modal cursor cannot apply its action directly.
    if spell.choices.modes.len() == 1
        && spell.choices.splices.is_empty()
        && vizier_content_magic::inspected_library_hand::decode(program).is_some()
    {
        return None;
    }
    if spell.choices.splices.is_empty()
        && definition.mode_choice.is_none()
        && !super::handles(program)
        && !super::destruction_program(program)
        // Miracle and dredge stage draws only in programs the evaluator owns.
        && (!super::requirements::admits_draw(program)
            || (!crate::game::miracle::draw::needed(engine)
                && !crate::game::dredge::requires_evaluator(engine, program)))
    {
        return None;
    }
    let reads_blessing = super::is_blessing_branch(program);
    let context = super::context::Context::Spell {
        object,
        spell,
        definition: definition.id,
    };
    // Use the common CR 608.2b retirement path before creating a resolving
    // marker. A fizzle does not resolve and therefore cannot grant Ascend.
    if let Some(outcome) = crate::game::resolve::target_legality::finish_if_all_targets_illegal(
        engine, meta, object, spell, definition,
    ) {
        return Some(outcome);
    }
    let evaluation = match context.new_evaluation(engine.rules_query()) {
        Ok(value) => value,
        Err(error) => return Some(faulted(error)),
    };
    if !reads_blessing
        && spell.choices.modes.len() <= 1
        && spell.choices.splices.is_empty()
        && let Some(outcome) = single_life_boundary(engine, meta, object, &context, &evaluation)
    {
        return Some(outcome);
    }
    // The Ascend resolution-start event grants the persistent designation.
    // Preview it before evaluating a branch that reads that designation.
    let prefix = if reads_blessing {
        let plan = super::resolution_prefix(engine, object);
        (!plan.before.is_empty())
            .then(|| super::Prefix::FinishInitial(crate::game::command::initial_mutations(plan)))
    } else {
        None
    };
    Some(super::run(engine, meta, object, evaluation, prefix))
}

// With no other effect in this selected invocation, the ordinary command
// planner can retain the choice before committing the life change or resolution.
fn single_life_boundary(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    context: &super::context::Context<'_>,
    initial: &crate::state::ProgramEvaluation,
) -> Option<MagicOutcome> {
    use crate::game::evaluator::{ProgramEffect, sequence::Stop};
    use vizier_rules::{Operation, ProposalKind};

    let (program, _) = engine.pack.verified_program(initial.program)?;
    let [
        prefix @ ..,
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if !prefix.iter().all(super::read_only_operation) {
        return None;
    }
    let mut evaluation = initial.clone();
    let chunk = context
        .resume(
            engine.rules_query(),
            object,
            &mut evaluation,
            u64::from(engine.work_budget),
        )
        .ok()?;
    let [ProgramEffect::LifeChange { player, amount }] = chunk.effects.as_slice() else {
        return None;
    };
    if chunk.stop != Stop::Effect
        || chunk.fizzled
        || *amount <= 0
        || !crate::game::life_replacement::has_order_choice(engine.rules_query(), *player).ok()?
    {
        return None;
    }
    let plan = context.plan_evaluation(engine, object, &evaluation, chunk.effects, true);
    Some(match plan {
        Ok(plan) => engine.commit_with_state_based_plan(
            meta,
            crate::state::RulesSource::Object(crate::state::ObjectReference::Live(object)),
            plan,
            engine.priority_starter(),
        ),
        Err(error) => faulted(error),
    })
}

pub(in crate::game) fn begin_after_spell_mode(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    selected: ModeId,
) -> MagicOutcome {
    let query = engine.rules_query();
    let Some(mut spell) = query.stack_spell(object).cloned() else {
        return faulted(EngineFault::StackObject);
    };
    let Some(definition) = engine.spell_ability(object) else {
        return faulted(EngineFault::AbilityDefinition);
    };
    let before = spell.choices.clone();
    spell.choices.modes.push(selected);
    let context = super::context::Context::Spell {
        object,
        spell: &spell,
        definition: definition.id,
    };
    let evaluation = match context.new_evaluation(query) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let mut prefix = super::resolution_prefix(engine, object);
    prefix.before.push(MagicEventKind::StackChoicesChanged {
        object,
        before,
        after: Box::new(spell.choices),
    });
    super::run(
        engine,
        meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(prefix)),
    )
}

pub(in crate::game) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &StackAbilityState,
) -> Option<MagicOutcome> {
    let definition = engine.pack.catalog().ability(ability.definition)?;
    let program_id =
        crate::game::triggers::selected_resolution_program(definition, ability, &ability.choices);
    let (program, _) = engine.pack.verified_program(program_id)?;
    if ability.choices.modes.len() == 1
        && vizier_content_magic::inspected_library_hand::decode(program).is_some()
    {
        return None;
    }
    // A single hand-cloak mode is a complete procedure owned by the private
    // region choice continuation, just like its nonmodal form.
    if ability.choices.modes.len() <= 1
        && vizier_content_magic::cloak_program::decode(program)
            .is_some_and(|instruction| instruction.procedure == vizier_rules::CloakProcedure::Hand)
    {
        return None;
    }

    if definition.resolution_object_choice.is_some() && ability.choices.ordered_objects.is_empty() {
        return None;
    }
    if definition.mode_choice.is_none()
        && !super::handles(program)
        && !crate::game::miracle::draw::needed(engine)
    {
        return None;
    }
    if definition.mode_choice.is_none()
        && !super::supports_invocation(definition, program)
        && (!super::requirements::admits_draw(program)
            || !crate::game::dredge::requires_evaluator(engine, program))
        && !super::supports_optional_color_invocation(definition, program)
    {
        return None;
    }
    match crate::game::triggers::resolution_condition_holds(
        engine.rules_query(),
        ability,
        definition,
    ) {
        Ok(false) => return None,
        Err(error) => return Some(faulted(error)),
        Ok(true) => {}
    }
    // Let the ordinary resolution owner finish an Aura's empty resolution.
    // An explicit damage-source program still needs its cursor: its attachment
    // query can recover the departed host, and provenance must survive planning.
    if crate::game::triggers::resolves_without_attachment(engine.rules_query(), definition, ability)
        && !program
            .captures
            .iter()
            .any(|capture| capture.tag == vizier_rules::DAMAGE_SOURCE_CAPTURE)
    {
        return None;
    }
    let evaluation =
        match super::context::Context::Ability(super::context::AbilityView::Live(ability))
            .new_evaluation(engine.rules_query())
        {
            Ok(value) => value,
            Err(error) => return Some(faulted(error)),
        };
    Some(super::run(engine, meta, object, evaluation, None))
}

pub(in crate::game) fn begin_after_payment(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &StackAbilityState,
    mut payment: crate::game::triggers::ResolutionPaymentContext,
) -> MagicOutcome {
    let Some(definition) = engine.pack.catalog().ability(ability.definition) else {
        return faulted(crate::game::EngineFault::AbilityDefinition);
    };
    let program_id =
        crate::game::triggers::selected_resolution_program(definition, ability, &payment.choices);
    let Some((program, _)) = engine.pack.verified_program(program_id) else {
        return faulted(crate::game::EngineFault::AbilityProgram);
    };
    if !super::supports_invocation(definition, program) {
        return faulted(crate::game::EngineFault::AbilityProgram);
    }
    let mut choices = std::mem::take(&mut payment.choices);
    let prefix = match crate::game::triggers::payment_prefix(engine, object, payment) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    if let Some(requests) = prefix.middle_zone_change_batches.first()
        && definition
            .resolution_payment
            .as_ref()
            .is_some_and(|payment| {
                matches!(
                    payment.cost,
                    vizier_content_magic::ResolutionPaymentCost::MoveSelectedPermanents { .. }
                )
            })
    {
        let Some(reference) = engine.rules_query().resolution_reference(object) else {
            return faulted(crate::game::EngineFault::StackObject);
        };
        let events = match engine.preview_boundary_prefix_events(
            meta,
            crate::state::RulesSource::Object(reference),
            prefix.clone(),
        ) {
            Ok((_, events)) => events,
            Err(error) => return faulted(error),
        };
        if let Err(error) = crate::game::resolution_object_payment::record_performed_count(
            definition,
            requests,
            &events,
            &mut choices,
        ) {
            return faulted(error);
        }
    }
    let evaluation = match crate::game::triggers::new_stack_evaluation_with_choices(
        engine.rules_query(),
        ability,
        &choices,
    ) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    super::run(
        engine,
        meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(prefix)),
    )
}

pub(in crate::game) fn is_resolving(engine: &MagicEngine, object: ObjectId) -> bool {
    engine.rules_query().is_resolving_object(object)
        && engine.in_flight.as_ref().is_some_and(|cursor| {
            cursor.subject == InFlightSubject::ResolutionAbility(object)
                && cursor.evaluation.is_some()
        })
}

pub(in crate::game) fn clear_completed_cursor(engine: &mut MagicEngine) -> Option<InFlightAction> {
    if engine
        .in_flight
        .as_ref()
        .is_some_and(|cursor| cursor.evaluation.is_some())
    {
        engine.in_flight.take()
    } else {
        None
    }
}

/// Continue the typed instruction tail after the counter's payment was decided. The
/// evaluator retains the paid prefix once, so replacements cannot ask it again.
pub(in crate::game) fn begin_after_counter_payment(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    mut prefix: crate::game::command::BoundaryPlan,
) -> MagicOutcome {
    let source = crate::state::RulesSource::Object(crate::state::ObjectReference::Live(object));
    if crate::game::mana_damage::has_damage(engine, &prefix) {
        prefix = match crate::game::mana_damage::prepare(engine, meta, &source, prefix) {
            Ok(crate::game::mana_damage::Plan::Complete(plan)) => *plan,
            Ok(crate::game::mana_damage::Plan::Choice(choice, progress)) => {
                return crate::game::mana_damage::suspend(engine, meta, &choice, progress);
            }
            Err(error) => return faulted(error),
        };
    }
    let prepared = (|| {
        let context = super::context::Context::load(engine.rules_query(), object)?;
        let mut evaluation = context.new_evaluation(engine.rules_query())?;
        let chunk = context.resume(engine.rules_query(), object, &mut evaluation, u64::MAX)?;
        if chunk.complete || !matches!(chunk.effects.as_slice(), [
            crate::game::evaluator::ProgramEffect::CounterTargetUnlessControllerPays { .. }
            | crate::game::evaluator::ProgramEffect::CounterTargetUnlessControllerPaysAlternatives { .. }
        ]) {
            return Err(crate::game::EngineFault::InvalidResolutionEffect);
        }
        Ok(evaluation)
    })();
    let evaluation = match prepared {
        Ok(evaluation) => evaluation,
        Err(error) => return faulted(error),
    };
    super::run(
        engine,
        meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(prefix)),
    )
}

/// Preserve a resolved object choice before a staged entry instruction can pause.
pub(in crate::game) fn begin_after_object_choice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    choices: &crate::state::StackChoices,
) -> Option<MagicOutcome> {
    let ability = engine
        .rules_query()
        .resolution_ability(object)?
        .into_owned();
    let definition = engine.pack.catalog().ability(ability.definition)?;
    let program = engine
        .pack
        .catalog()
        .program(definition.programs.resolution?)?;
    if !crate::game::program_action::contains(
        &program.operations,
        vizier_rules::ActionKind::MeldObjects,
    ) && !super::chosen_movement::supports(definition, program)
    {
        return None;
    }
    let evaluation = match crate::game::triggers::new_stack_evaluation_with_choices(
        engine.rules_query(),
        &ability,
        choices,
    ) {
        Ok(value) => value,
        Err(error) => return Some(faulted(error)),
    };
    let mut prefix = crate::game::command::BoundaryPlan::default();
    if ability.choices != *choices {
        prefix
            .before
            .push(crate::state::MagicEventKind::StackChoicesChanged {
                object,
                before: ability.choices.clone(),
                after: Box::new(choices.clone()),
            });
    }
    Some(super::run(
        engine,
        meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(prefix)),
    ))
}
