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
        && spell.choices.splices().is_empty()
        && vizier_content_magic::inspected_library_hand::decode(program).is_some()
    {
        return None;
    }
    if spell.choices.modes.len() == 1
        && spell.choices.splices().is_empty()
        && crate::game::sole_question::is_all_of(program)
    {
        return None;
    }
    let body_follows = super::supports_actions(program)
        && super::requirements::knows_actions(program)
        && crate::game::event_body::needs_cursor(engine.rules_query(), program);
    if spell.choices.splices().is_empty()
        && definition.mode_choice.is_none()
        && !body_follows
        && !super::handles(program)
        && !super::destruction_program(program)
        // Miracle and dredge stage draws only in programs the evaluator owns.
        && (!super::requirements::admits_draw(program)
            || (!crate::game::miracle::draw::needed(engine)
                && !crate::game::dredge::requires_evaluator(engine, program)))
    {
        return None;
    }
    // A spell with ascend that reads the blessing after its first operation
    // previews it too: the ascend check is the start of its resolution.
    let reads_blessing =
        super::is_blessing_branch(program) || crate::game::ascend::spell_ascends(engine, object);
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
        && spell.choices.splices().is_empty()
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
    begin_after_spell_decision(engine, meta, object, |choices| choices.modes.push(selected))
}

/// The object that the controller chose before the resolution began joins the
/// choices of the spell in the boundary that starts the cursor.
pub(in crate::game) fn begin_after_spell_object(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    selected: ObjectId,
) -> MagicOutcome {
    begin_after_spell_decision(engine, meta, object, |choices| {
        choices
            .ordered_objects
            .push(crate::state::ObjectReference::Live(selected));
    })
}

fn begin_after_spell_decision(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    decide: impl FnOnce(&mut crate::state::StackChoices),
) -> MagicOutcome {
    let query = engine.rules_query();
    let Some(mut spell) = query.stack_spell(object).cloned() else {
        return faulted(EngineFault::StackObject);
    };
    let Some(definition) = engine.spell_ability(object) else {
        return faulted(EngineFault::AbilityDefinition);
    };
    let before = spell.choices.clone();
    decide(&mut spell.choices);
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
        before: Box::new(before),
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
    if ability.choices.modes.len() <= 1 && crate::game::sole_question::is_all_of(program) {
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

    // A copy of another object that is the one effect of its program is a
    // whole effect of `copy_spell::resolve_ability`, which asks for the new
    // targets and for the order of the copies. A mode of a modal ability is
    // such a program too (rule 700.2).
    if !super::stack_copy::sequenced(program)
        && [
            vizier_rules::ActionKind::CopyStackObject,
            vizier_rules::ActionKind::CopyStackObjectForEach,
        ]
        .into_iter()
        .any(|kind| {
            program
                .required_capabilities
                .contains(&vizier_rules::Capability::CoreAction(kind))
        })
    {
        return None;
    }

    if definition.resolution_object_choice.is_some() && ability.choices.ordered_objects.is_empty() {
        return None;
    }
    // An event body can ask, and an instruction can follow the event that a
    // body replaces. Both run on the cursor.
    let body_cursor = super::supports_actions(program)
        && (definition.programs.event_body == Some(program_id)
            || (super::requirements::knows_actions(program)
                && crate::game::event_body::needs_cursor(engine.rules_query(), program)));
    // A token with devour asks while the ability that creates it resolves.
    let body_cursor = body_cursor
        || (super::supports_actions(program)
            && super::devour::creates_devourer(engine, definition));
    if definition.mode_choice.is_none()
        && !body_cursor
        && !super::handles_ability(program)
        && !crate::game::miracle::draw::needed(engine)
    {
        return None;
    }
    if definition.mode_choice.is_none()
        && !body_cursor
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
    // Let the ordinary resolution owner finish the ability of an Aura whose
    // attached object left. An explicit damage-source program still needs its
    // cursor: its attachment query can recover the departed host, and
    // provenance must survive planning.
    // A sequence with a copy also needs it: an Aura on a player has no attached
    // object, and only the cursor resolves the sequence.
    if !super::stack_copy::sequenced(program)
        && crate::game::triggers::resolves_without_attachment(
            engine.rules_query(),
            definition,
            ability,
        )
        && !runs_only_here(engine.rules_query(), program, definition, ability)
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

/// Whether the program has each input and the ordinary resolution owner cannot
/// run it: it asks a player, or it reads what one of its own events commits.
/// "When enchanted creature dies" needs no attached object (rule 603.10a). The
/// work is linear in the program.
fn runs_only_here(
    engine: crate::game::query::RulesQuery<'_>,
    program: &vizier_rules::Program,
    definition: &vizier_content_magic::AbilityDefinition,
    ability: &StackAbilityState,
) -> bool {
    (super::reads_committed_results(&program.operations)
        || vizier_content_magic::any_operation(&program.operations, &|operation| {
            use vizier_rules::Operation;
            // An action can ask internally, without a separate Choose operation.
            matches!(
                operation,
                Operation::Choose { .. } | Operation::PayCost { .. }
            ) || matches!(operation, Operation::ApplyAction { kind, .. }
                    if super::requirements::uses_evaluator(*kind)
                        && vizier_rules::choice_prefix::suspends(operation))
        }))
        && crate::game::triggers::stack_parameters(
            engine,
            program,
            definition,
            ability,
            &ability.choices,
            None,
        )
        .is_some()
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
    if !super::supports_invocation(definition, program)
        && !super::asks_after_decision(definition, program_id, program)
    {
        return faulted(crate::game::EngineFault::AbilityProgram);
    }
    let mut choices = std::mem::take(&mut payment.choices);
    let moves_objects = !payment.zone_change_requests.is_empty();
    let prefix = match crate::game::triggers::payment_prefix(engine, object, payment) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let arrival = crate::game::collect_evidence::with_arrival(definition);
    let mut staged = None;
    if let Some(requests) = prefix.middle_zone_change_batches.first()
        && definition
            .resolution_payment
            .as_ref()
            .is_some_and(|payment| {
                matches!(
                    payment.cost,
                    vizier_content_magic::ResolutionPaymentCost::MoveSelectedPermanents { .. }
                ) || arrival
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
            Ok((state, events)) => {
                if arrival {
                    staged = Some(state);
                }
                events
            }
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
    let mut prefix = prefix;
    let mut ability = ability.clone();
    // A recipient root starts the evaluation from the choices of the stack
    // ability. Keep there what the earlier decision chose, so that the root
    // and this resolution start from the same parameters.
    if super::requirements::asks_attacked(program) {
        let decided = decided_choices(&ability.choices, &choices, moves_objects);
        if decided != ability.choices {
            prefix
                .before
                .push(crate::state::MagicEventKind::StackChoicesChanged {
                    object,
                    before: Box::new(ability.choices.clone()),
                    after: Box::new(decided.clone()),
                });
            ability.choices = decided;
        }
        choices = ability.choices.clone();
    }
    // An arrival exists only in the preview. Bind the receipt in that
    // state, while the prefix still owns the actual payment transaction.
    let bind = |engine: &MagicEngine| {
        crate::game::triggers::new_stack_evaluation_with_choices(
            engine.rules_query(),
            &ability,
            &choices,
        )
    };
    let bound = match staged {
        Some(state) => engine.query_staged_state(state, bind),
        None => bind(engine),
    };
    let evaluation = match bound {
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

/// The announced choices with the numbers and the objects that a decision of
/// this resolution chose. An object that the decision moves is not kept: its
/// reference ends with the move (CR 400.7).
fn decided_choices(
    announced: &crate::state::StackChoices,
    decision: &crate::state::StackChoices,
    moves_objects: bool,
) -> crate::state::StackChoices {
    let mut choices = announced.clone();
    choices.variables.extend(decision.variables.clone());
    if !moves_objects {
        choices
            .ordered_objects
            .extend(decision.ordered_objects.iter().cloned());
    }
    choices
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

/// Preserve a resolved object choice before a staged entry instruction can pause.
pub(in crate::game) fn begin_after_object_choice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    choices: &crate::state::StackChoices,
    searched: Option<crate::state::MagicEventKind>,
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
    prefix.after.extend(searched);
    if ability.choices != *choices {
        prefix
            .before
            .push(crate::state::MagicEventKind::StackChoicesChanged {
                object,
                before: Box::new(ability.choices.clone()),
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
