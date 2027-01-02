//! Copied text is an ordered invocation of the same verified spell interpreter.
use super::context::Context;
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{
    EngineFault, MagicEngine,
    query::{AbilityTargetQueries, RulesQuery, TargetObservation},
};
use crate::state::{ProgramEvaluation, StackChoices};
use vizier_content_magic::{AbilityDefId, AbilityDefinition, TargetGroupDefinition};
use vizier_core::ObjectId;
use vizier_rules::{Operation, choice_prefix::ChoicePosition};

pub(super) fn selected<'a>(
    query: RulesQuery<'a>,
    context: &Context<'_>,
    ordinal: u32,
) -> Option<(&'a AbilityDefinition, StackChoices)> {
    let (ability, offset) = spliced(query, context, ordinal)?;
    let Context::Spell { spell, .. } = context else {
        return None;
    };
    let mut choices = super::modal::mode_choices(&spell.choices, offset, ability.targets.len())?;
    choices.modes.clear();
    Some((ability, choices))
}

/// The ability of the spliced text at `ordinal` and the target groups before
/// its own.
fn spliced<'a>(
    query: RulesQuery<'a>,
    context: &Context<'_>,
    ordinal: u32,
) -> Option<(&'a AbilityDefinition, usize)> {
    let Context::Spell {
        spell, definition, ..
    } = context
    else {
        return None;
    };
    let index = usize::try_from(ordinal).ok()?;
    let text = spell.choices.splices().get(index)?;
    let ability = query.pack.spell_ability_of_face(text.face)?;
    let host = query.pack.catalog().ability(*definition)?;
    let mut offset = host_target_count(context, host)?;
    for text in spell.choices.splices().iter().take(index) {
        offset = offset.checked_add(query.pack.spell_ability_of_face(text.face)?.targets.len())?;
    }
    Some((ability, offset))
}

/// The target groups of the spell's own text: of its chosen modes, or all.
fn host_target_count(context: &Context<'_>, host: &AbilityDefinition) -> Option<usize> {
    let Context::Spell { spell, .. } = context else {
        return None;
    };
    if let Some(modal) = &host.mode_choice {
        spell
            .choices
            .modes
            .iter()
            .try_fold(0usize, |count, chosen| {
                count.checked_add(
                    modal
                        .modes
                        .iter()
                        .find(|mode| mode.ordinal == chosen.0)?
                        .targets
                        .len(),
                )
            })
    } else {
        Some(host.targets.len())
    }
}

/// Give `test` the spell's own targets, when it has no modes, and those of
/// each spliced text.
pub(super) fn for_each_program(
    query: RulesQuery<'_>,
    context: &Context<'_>,
    test: &mut impl FnMut(
        AbilityDefId,
        &[TargetGroupDefinition],
        &StackChoices,
        TargetObservation,
        usize,
    ),
) {
    let Context::Spell {
        spell, definition, ..
    } = context
    else {
        return;
    };
    let count = spell.choices.splices().len();
    let Some(host) = query.pack.catalog().ability(*definition) else {
        return;
    };
    if count == 0 {
        return;
    }
    if host.mode_choice.is_none()
        && let Some(local) = super::modal::mode_choices(&spell.choices, 0, host.targets.len())
    {
        test(
            host.id,
            &host.targets,
            &local,
            TargetObservation::default(),
            0,
        );
    }
    for ordinal in (0..).take(count) {
        let (Some((ability, local)), Some((_, offset))) = (
            selected(query, context, ordinal),
            spliced(query, context, ordinal),
        ) else {
            return;
        };
        let observation = TargetObservation::default();
        test(ability.id, &ability.targets, &local, observation, offset);
    }
}

pub(super) fn new(
    query: RulesQuery<'_>,
    context: &Context<'_>,
    ordinal: u32,
) -> Result<ProgramEvaluation, EngineFault> {
    let (definition, choices) =
        selected(query, context, ordinal).ok_or(EngineFault::AbilityDefinition)?;
    let (program, report) = query
        .pack
        .verified_program(
            definition
                .primary_program()
                .ok_or(EngineFault::AbilityProgram)?,
        )
        .ok_or(EngineFault::AbilityProgram)?;
    let Context::Spell { object, .. } = context else {
        return Err(EngineFault::StackObject);
    };
    let parameters = crate::game::resolve::spell_program_inputs_for_source(
        program,
        definition,
        &choices,
        context.controller(),
        &query
            .resolution_reference(*object)
            .ok_or(EngineFault::StackObject)?,
    )
    .ok_or(EngineFault::ProgramEvaluation)?;
    Ok(ProgramEvaluation {
        caller: None,
        splice_ordinal: Some(ordinal),
        mode_ordinal: None,
        clash_replenished_work: 0,
        completed_vote: None,
        entry_copy_answers: Vec::new(),
        awaits_discard_placement: false,
        completed_mode_credit: 0,
        program: definition
            .primary_program()
            .ok_or(EngineFault::AbilityProgram)?,
        continuation: crate::state::EvaluationContinuation::new(
            program,
            parameters,
            report.register_count,
            report.worst_case_work,
        )
        .map_err(|_| EngineFault::ProgramEvaluation)?,
        requests: std::collections::VecDeque::new(),
    })
}

pub(super) fn valid(
    query: RulesQuery<'_>,
    context: &Context<'_>,
    evaluation: &ProgramEvaluation,
) -> bool {
    evaluation.mode_ordinal.is_none()
        && evaluation
            .splice_ordinal
            .and_then(|ordinal| selected(query, context, ordinal))
            .is_some_and(|(ability, _)| ability.primary_program() == Some(evaluation.program))
}

pub(super) fn next(
    query: RulesQuery<'_>,
    context: &Context<'_>,
    evaluation: &ProgramEvaluation,
) -> Result<Option<ProgramEvaluation>, EngineFault> {
    let Context::Spell { spell, .. } = context else {
        return Ok(None);
    };
    let next = evaluation
        .splice_ordinal
        .map_or(Some(0), |ordinal| ordinal.checked_add(1))
        .ok_or(EngineFault::ProgramEvaluation)?;
    if usize::try_from(next).map_err(|_| EngineFault::ProgramEvaluation)?
        >= spell.choices.splices().len()
    {
        return Ok(None);
    }
    let mut next = new(query, context, next)?;
    next.completed_mode_credit = evaluation
        .completed_mode_credit
        .checked_add(evaluation.continuation.state.remaining_work)
        .ok_or(EngineFault::ProgramEvaluation)?;
    Ok(Some(next))
}

/// The program of each spliced text of the spell.
pub(super) fn programs<'a>(
    query: RulesQuery<'a>,
    context: &Context<'_>,
) -> impl Iterator<Item = (u32, &'a vizier_rules::Program, u64)> {
    let count = match context {
        Context::Spell { spell, .. } => spell.choices.splices().len(),
        Context::Ability(_) | Context::Inherent { .. } => 0,
    };
    (0..).take(count).filter_map(move |ordinal| {
        let program = selected(query, context, ordinal)?.0.primary_program()?;
        let (program, report) = query.pack.verified_program(program)?;
        Some((ordinal, program, report.worst_case_work))
    })
}

/// The evaluation of the spliced text that waits: the one of the cursor, or,
/// for a root that a recipient builds, the only spliced text that holds the
/// instruction while the spell's own text does not. The earlier texts are a
/// finished prefix of the resolution. The work is linear in the operations of
/// the texts.
pub(super) fn waiting(
    engine: &MagicEngine,
    context: &Context<'_>,
    object: ObjectId,
    waits: &impl Fn(&Operation) -> bool,
) -> Result<Option<ProgramEvaluation>, EngineFault> {
    let query = engine.rules_query();
    if programs(query, context).next().is_none() {
        return Ok(None);
    }
    let retained = engine
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.subject.object_opt() == Some(object))
        .and_then(|cursor| cursor.evaluation.as_ref());
    let holds = |program: &vizier_rules::Program| {
        ChoicePosition::find(&program.operations, waits).is_none_or(|found| !found.is_empty())
    };
    let ordinal = if let Some(retained) = retained {
        retained.splice_ordinal
    } else {
        let own = query
            .pack
            .verified_program(context.program())
            .is_some_and(|(program, _)| holds(program))
            || (1..=super::modal::occurrences(query, context)).any(|ordinal| {
                super::modal::occurrence_program(query, context, ordinal)
                    .is_ok_and(|(program, _)| holds(program))
            });
        let mut holders = programs(query, context).filter(|(_, program, _)| holds(program));
        match (own, holders.next(), holders.next()) {
            (false, Some((ordinal, ..)), None) => Some(ordinal),
            _ => None,
        }
    };
    let Some(ordinal) = ordinal else {
        return Ok(None);
    };
    let mut evaluation = new(query, context, ordinal)?;
    // The unused work of the finished texts is a budget, not a rules fact.
    if let Some(retained) = retained {
        let mut limit = query
            .pack
            .verified_program(context.program())
            .ok_or(EngineFault::AbilityProgram)?
            .1
            .worst_case_work;
        let modes = (1..=super::modal::occurrences(query, context))
            .map(|mode| Ok(super::modal::occurrence_program(query, context, mode)?.1));
        let earlier = programs(query, context)
            .filter(|(earlier, ..)| *earlier < ordinal)
            .map(|(.., work)| Ok(work));
        for work in modes.chain(earlier) {
            limit = limit
                .checked_add(work?)
                .ok_or(EngineFault::ProgramEvaluation)?;
        }
        if retained.completed_mode_credit > limit {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        evaluation.completed_mode_credit = retained.completed_mode_credit;
    }
    Ok(Some(evaluation))
}

pub(super) fn resume(
    query: RulesQuery<'_>,
    object: ObjectId,
    context: &Context<'_>,
    evaluation: &mut ProgramEvaluation,
    work: u64,
) -> Result<crate::game::evaluator::sequence::Chunk, EngineFault> {
    let ordinal = evaluation
        .splice_ordinal
        .ok_or(EngineFault::AbilityProgram)?;
    let (definition, choices) =
        selected(query, context, ordinal).ok_or(EngineFault::AbilityDefinition)?;
    let (_, offset) = spliced(query, context, ordinal).ok_or(EngineFault::AbilityDefinition)?;
    if definition
        .primary_program()
        .ok_or(EngineFault::AbilityProgram)?
        != evaluation.program
    {
        return Err(EngineFault::AbilityProgram);
    }
    let (program, _) = query
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let source = context.source(query, object)?;
    let mut chunk = evaluation
        .continuation
        .resume(
            &AbilityTargetQueries {
                observation: crate::game::query::TargetObservation::default(),
                query,
                ability: definition.id,
                groups: &definition.targets,
                choices: &choices,
                source_controller: context.controller(),
                source: source.clone(),
                variables: Some(&choices.variables),
                settled: super::settled::settled(query, object, context, offset),
            },
            query.pack.ruleset(),
            program,
            crate::game::evaluator::sequence::Mode::SliceUntilEffect { work },
        )
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    crate::game::text_words::program_effects(query, &source, &mut chunk.effects);
    Ok(chunk)
}

pub(super) fn added_work(
    query: RulesQuery<'_>,
    context: &Context<'_>,
    after: Option<u32>,
) -> Result<u64, EngineFault> {
    let Context::Spell { spell, .. } = context else {
        return Ok(0);
    };
    spell
        .choices
        .splices()
        .iter()
        .enumerate()
        .filter(|(index, _)| after.is_none_or(|ordinal| *index > ordinal as usize))
        .try_fold(0u64, |total, (_, text)| {
            let ability = query
                .pack
                .spell_ability_of_face(text.face)
                .ok_or(EngineFault::AbilityDefinition)?;
            let (_, report) = query
                .pack
                .verified_program(
                    ability
                        .primary_program()
                        .ok_or(EngineFault::AbilityProgram)?,
                )
                .ok_or(EngineFault::AbilityProgram)?;
            total
                .checked_add(report.worst_case_work)
                .ok_or(EngineFault::ProgramEvaluation)
        })
}

pub(super) fn all_targets_illegal(
    query: RulesQuery<'_>,
    object: ObjectId,
    context: &Context<'_>,
) -> Option<bool> {
    let Context::Spell {
        spell, definition, ..
    } = context
    else {
        return None;
    };
    if spell.choices.splices().is_empty() {
        return None;
    }
    if spell
        .choices
        .target_groups
        .iter()
        .all(|group| group.targets.is_empty())
    {
        return Some(false);
    }
    let host = query.pack.catalog().ability(*definition)?;
    let host_illegal = if host.mode_choice.is_some() {
        super::modal::all_targets_illegal(query, object, context)?
    } else {
        let choices = super::modal::mode_choices(&spell.choices, 0, host.targets.len())?;
        choices
            .target_groups
            .iter()
            .all(|group| group.targets.is_empty())
            || (AbilityTargetQueries {
                observation: crate::game::query::TargetObservation::default(),
                query,
                ability: host.id,
                groups: &host.targets,
                choices: &choices,
                source_controller: spell.controller,
                source: context.source(query, object).ok()?,
                variables: Some(&choices.variables),
                settled: super::settled::settled(query, object, context, 0),
            })
            .all_selected_targets_illegal()
    };
    if !host_illegal {
        return Some(false);
    }
    for index in 0..spell.choices.splices().len() {
        let ordinal = u32::try_from(index).ok()?;
        let (ability, choices) = selected(query, context, ordinal)?;
        let (_, offset) = spliced(query, context, ordinal)?;
        if choices
            .target_groups
            .iter()
            .any(|group| !group.targets.is_empty())
            && !(AbilityTargetQueries {
                observation: crate::game::query::TargetObservation::default(),
                query,
                ability: ability.id,
                groups: &ability.targets,
                choices: &choices,
                source_controller: spell.controller,
                source: context.source(query, object).ok()?,
                variables: Some(&choices.variables),
                settled: super::settled::settled(query, object, context, offset),
            })
            .all_selected_targets_illegal()
        {
            return Some(false);
        }
    }
    Some(true)
}
