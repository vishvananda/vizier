//! Stage a typed prefix before a resolution-time creature choice and its action tail.

use vizier_core::ObjectId;
use vizier_rules::{ActionKind, Operation};

use super::command::faulted;
use super::evaluator::{CoreActionEffect, ProgramEffect, sequence};
use super::query::AbilityTargetQueries;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{MagicEventKind, ObjectReference, SpellState};

fn tail_start(program: &vizier_rules::Program) -> Option<usize> {
    if let [
        Operation::ConstInt { out: life, value },
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::LifeChange,
            inputs: gained,
        },
        Operation::ConstInt { out: amount, .. },
        Operation::ApplyAction {
            kind: ActionKind::Bolster,
            inputs,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    {
        let [player] = program.parameters.as_slice() else {
            return None;
        };
        return (*value > 0
            && gained.as_slice() == [*player, *life]
            && inputs.as_slice() == [*player, *amount])
        .then_some(2);
    }
    let prefix = program.operations.iter().position(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::CounterTargetUnlessControllerPays
                    | ActionKind::RelocateObject
                    | ActionKind::RevealHandDiscardByChooser,
                ..
            }
        )
    })?;
    // The compiler's composed tail is self contained: a controller parameter,
    // two typed constants and one Amass action. Never skip arbitrary control flow.
    let [
        Operation::ConstInt { out: amount, .. },
        Operation::ConstSubtype { out: subtype, .. },
        Operation::ApplyAction {
            kind: ActionKind::Amass,
            inputs,
            ..
        },
        Operation::Return,
    ] = program.operations.get(prefix + 1..)?
    else {
        return None;
    };
    let [player, actual_amount, actual_subtype] = inputs.as_slice() else {
        return None;
    };
    (program.parameters.contains(player)
        && *actual_amount == *amount
        && *actual_subtype == *subtype)
        .then_some(prefix + 1)
}

pub(in crate::game) fn has_choice_tail(engine: &MagicEngine, object: ObjectId) -> bool {
    engine
        .rules_query()
        .stack_spell(object)
        .and_then(|spell| engine.pack.catalog().program(spell.program))
        .is_some_and(|program| tail_start(program).is_some())
}

pub(in crate::game) fn has_relocation_prefix(engine: &MagicEngine, object: ObjectId) -> bool {
    engine
        .rules_query()
        .stack_spell(object)
        .and_then(|spell| engine.pack.catalog().program(spell.program))
        .is_some_and(|program| {
            tail_start(program).is_some()
                && super::program_action::contains(&program.operations, ActionKind::RelocateObject)
        })
}

pub(in crate::game) fn begin_prefix(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    spell: &SpellState,
) -> MagicOutcome {
    let prepared = (|| {
        let ability = engine
            .spell_ability(object)
            .ok_or(EngineFault::AbilityDefinition)?;
        let mut effects = super::resolution_staged_spell::evaluate_program(
            engine.rules_query(),
            object,
            spell,
            ability,
            spell.program,
        )?;
        if !matches!(
            effects.as_slice(),
            [
                ProgramEffect::Proposal(crate::state::EvaluatedProposal::ZoneMove(_)),
                ProgramEffect::CoreAction(CoreActionEffect::Amass { .. })
            ] | [
                ProgramEffect::LifeChange { .. },
                ProgramEffect::CoreAction(CoreActionEffect::Bolster { .. })
            ]
        ) {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        effects.pop();
        let plan = engine.plan_spell_effects(object, spell, effects)?;
        engine.staged_spell_boundary(
            object,
            plan,
            super::resolve::StagedSpellPrelude::default(),
            false,
        )
    })();
    match prepared {
        Ok(prefix) => finish_prefix(engine, meta, object, spell, prefix),
        Err(error) => faulted(error),
    }
}

/// Stage preceding effects through the reducer, then choose using that state.
/// State-based actions and triggers wait until the chosen-object tail finishes.
pub(in crate::game) fn finish_prefix(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    spell: &SpellState,
    mut prefix: super::command::BoundaryPlan,
) -> MagicOutcome {
    use super::command::{BoundaryPreparation, ResolutionDecision, initial_mutations};
    use super::in_flight::{InFlightStage, InFlightSubject};
    let source = crate::state::RulesSource::Object(ObjectReference::Live(object));
    if super::mana_damage::has_damage(engine, &prefix) {
        prefix = match super::mana_damage::prepare(engine, meta, &source, prefix) {
            Ok(super::mana_damage::Plan::Complete(plan)) => *plan,
            Ok(super::mana_damage::Plan::Choice(choice, progress)) => {
                return super::mana_damage::suspend(engine, meta, &choice, progress);
            }
            Err(error) => return faulted(error),
        };
    }
    let prefix = match engine.prepare_boundary_plan(prefix) {
        Ok(BoundaryPreparation::Ready(plan)) => *plan,
        Ok(_) => return faulted(EngineFault::InvalidResolutionEffect),
        Err(error) => return faulted(error),
    };
    let preview = match engine.preview_boundary_prefix(meta, source.clone(), prefix.clone()) {
        Ok(state) => state,
        Err(error) => return faulted(error),
    };
    let prepared = engine.query_staged_state_with_cursor(preview, None, |view| {
        let candidates = if super::bolster::is_program(view, spell.program) {
            super::bolster::current_spell_candidates(view, object)
        } else {
            super::amass::current_spell_candidates(view, object)
        }
        .ok_or(EngineFault::InvalidResolutionEffect)?;
        if !candidates.is_empty() {
            return Ok((candidates, None));
        }
        let effects = evaluate_tail(view, object, spell)?;
        let plan = view.plan_spell_effects(object, spell, effects)?;
        let tail = view.staged_spell_boundary(
            object,
            plan,
            super::resolve::StagedSpellPrelude::default(),
            true,
        )?;
        let BoundaryPreparation::Ready(tail) = view.prepare_boundary_plan(tail)? else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        Ok((candidates, Some(*tail)))
    });
    let (candidates, tail) = match prepared {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let mut initial = initial_mutations(prefix);
    if let Some(tail) = tail {
        initial.mutations.extend(initial_mutations(tail).mutations);
        return engine.commit_prepared_initial(
            meta,
            source,
            initial,
            Some(engine.priority_starter()),
        );
    }
    engine.commit_resolution_pause_initial(
        meta,
        source,
        initial,
        ResolutionDecision {
            subject: InFlightSubject::ResolutionSpell(object),
            player: spell.controller,
            stage: InFlightStage::ObjectChoice {
                candidates,
                chosen: Vec::new(),
            },
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None,
            answers: super::command::ResolutionAnswers::default(),
        },
    )
}

pub(in crate::game) fn finish_choice_tail(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    spell: &SpellState,
    mutations: Vec<MagicEventKind>,
) -> MagicOutcome {
    let effects = match evaluate_tail(engine, object, spell) {
        Ok(effects) => effects,
        Err(error) => return faulted(error),
    };
    engine.resolve_staged_program_spell(
        meta,
        object,
        spell,
        effects,
        super::resolve::StagedSpellPrelude {
            mutations,
            ..super::resolve::StagedSpellPrelude::default()
        },
    )
}

fn evaluate_tail(
    engine: &MagicEngine,
    object: ObjectId,
    spell: &SpellState,
) -> Result<Vec<ProgramEffect>, EngineFault> {
    let ability = engine
        .spell_ability(object)
        .ok_or(EngineFault::AbilityDefinition)?;
    let (program, verification) = engine
        .pack
        .verified_program(spell.program)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let start = tail_start(program).ok_or(EngineFault::ProgramEvaluation)?;
    let parameters =
        super::resolve::spell_program_inputs(program, ability, &spell.choices, spell.controller)
            .ok_or(EngineFault::ProgramEvaluation)?;
    let queries = AbilityTargetQueries {
        observation: crate::game::query::TargetObservation::default(),
        query: engine.rules_query(),
        ability: ability.id,
        groups: &ability.targets,
        choices: &spell.choices,
        source_controller: spell.controller,
        source: ObjectReference::Live(object),
        variables: Some(&spell.choices.variables),
    };
    let mut continuation = crate::state::EvaluationContinuation::new(
        program,
        parameters,
        verification.register_count,
        verification.worst_case_work,
    )
    .map_err(|_| EngineFault::ProgramEvaluation)?;
    continuation.cursor.root_next =
        u32::try_from(start).map_err(|_| EngineFault::ProgramEvaluation)?;
    let chunk = continuation
        .resume(
            &queries,
            engine.pack.ruleset(),
            program,
            sequence::Mode::Drain,
        )
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    if !chunk.complete
        || !matches!(
            chunk.effects.as_slice(),
            [ProgramEffect::CoreAction(
                CoreActionEffect::Amass { .. } | CoreActionEffect::Bolster { .. }
            )]
        )
    {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    Ok(chunk.effects)
}
