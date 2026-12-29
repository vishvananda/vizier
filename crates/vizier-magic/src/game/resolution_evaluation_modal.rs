//! Modal continuations bind each mode independently and advance in printed order.
use super::context::Context;
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{
    EngineFault,
    query::{AbilityTargetQueries, RulesQuery},
};
use crate::state::{ProgramEvaluation, StackChoices, TargetSpecId};
use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, ModeDefinition, TargetGroupDefinition,
};
use vizier_core::ObjectId;

#[cfg(test)]
#[path = "resolution_evaluation_modal_draw_tests.rs"]
mod draw_tests;

fn invocation<'a>(
    query: RulesQuery<'a>,
    context: &'a Context<'_>,
) -> Option<(&'a AbilityDefinition, &'a StackChoices)> {
    let (id, choices) = match context {
        Context::Spell {
            spell, definition, ..
        } => (*definition, &spell.choices),
        Context::Ability(ability) => (ability.definition, &ability.choices),
        Context::Inherent { .. } => return None,
    };
    Some((query.pack.catalog().ability(id)?, choices))
}

pub(super) fn has_prefix(query: RulesQuery<'_>, context: &Context<'_>) -> bool {
    invocation(query, context).is_some_and(|(definition, _)| {
        definition.mode_choice.is_some()
            && query
                .pack
                .verified_program(context.program())
                .is_some_and(|(program, _)| {
                    program.operations.iter().any(|operation| {
                        matches!(
                            operation,
                            vizier_rules::Operation::Query {
                                kind: vizier_rules::QueryKind::GiftWasPromised,
                                ..
                            }
                        )
                    })
                })
    })
}

/// The target groups of the invocation before those of the mode at `ordinal`.
fn target_offset(query: RulesQuery<'_>, context: &Context<'_>, ordinal: u32) -> Option<usize> {
    let (definition, choices) = invocation(query, context)?;
    let modes = &definition.mode_choice.as_ref()?.modes;
    let earlier = usize::try_from(ordinal.checked_sub(1)?).ok()?;
    choices
        .modes
        .iter()
        .take(earlier)
        .try_fold(0, |count, chosen| {
            let mode = modes.iter().find(|mode| mode.ordinal == chosen.0)?;
            Some(count + mode.targets.len())
        })
}

/// Give `test` each selected mode with the targets that it validates, or the
/// one program of an invocation without modes and spliced text.
pub(super) fn for_each_program(
    query: RulesQuery<'_>,
    context: &Context<'_>,
    test: &mut impl FnMut(
        AbilityDefId,
        &[TargetGroupDefinition],
        &StackChoices,
        crate::game::query::TargetObservation,
        usize,
    ),
) {
    let Some((definition, choices)) = invocation(query, context) else {
        return;
    };
    if definition.mode_choice.is_none() {
        if choices.splices().is_empty() {
            let observation = observation(query, context, definition);
            test(definition.id, &definition.targets, choices, observation, 0);
        }
        return;
    }
    for ordinal in (1..).take(choices.modes.len()) {
        let (Some((body, mode, local)), Some(offset)) = (
            selected(query, context, ordinal),
            target_offset(query, context, ordinal),
        ) else {
            return;
        };
        let observation = observation(query, context, body);
        test(body.id, &mode.targets, &local, observation, offset);
    }
}

/// The number of selected occurrences. It is zero for a resolution without
/// modes, or with a part before its modes.
pub(super) fn occurrences(query: RulesQuery<'_>, context: &Context<'_>) -> u32 {
    first(query, context)
        .and_then(|_| invocation(query, context))
        .and_then(|(_, choices)| u32::try_from(choices.modes.len()).ok())
        .unwrap_or(0)
}

/// The worst-case work and the instructions of one selected occurrence.
pub(super) fn occurrence_program<'a>(
    query: RulesQuery<'a>,
    context: &Context<'_>,
    ordinal: u32,
) -> Result<(&'a vizier_rules::Program, u64), EngineFault> {
    let program = selected(query, context, ordinal)
        .ok_or(EngineFault::AbilityProgram)?
        .1
        .program;
    let (program, report) = query
        .pack
        .verified_program(program)
        .ok_or(EngineFault::AbilityProgram)?;
    Ok((program, report.worst_case_work))
}

pub(super) fn first(query: RulesQuery<'_>, context: &Context<'_>) -> Option<u32> {
    let (definition, choices) = invocation(query, context)?;
    definition.mode_choice.as_ref()?;
    if has_prefix(query, context) {
        return None;
    }
    (!choices.modes.is_empty()).then_some(1)
}

fn selected<'a>(
    query: RulesQuery<'a>,
    context: &'a Context<'_>,
    ordinal: u32,
) -> Option<(&'a AbilityDefinition, &'a ModeDefinition, StackChoices)> {
    let (definition, choices) = invocation(query, context)?;
    let modes = &definition.mode_choice.as_ref()?.modes;
    let mut offset = 0;
    for (index, chosen) in choices.modes.iter().enumerate() {
        let mode = modes.iter().find(|mode| mode.ordinal == chosen.0)?;
        if u32::try_from(index + 1).ok()? == ordinal {
            return Some((
                query
                    .pack
                    .fused_spell_body(definition, ordinal)
                    .unwrap_or(definition),
                mode,
                mode_choices(choices, offset, mode.targets.len())?,
            ));
        }
        offset += mode.targets.len();
    }
    None
}

/// Recover the exact selected occurrence and its locked local targets for an
/// in-flight evaluation. The ordinal is an occurrence position (not a mode
/// identifier), and the program must still be the one attached to that mode.
/// This is also the binding boundary for resumable mode-local decisions.
pub(super) fn selected_for_evaluation<'a>(
    query: RulesQuery<'a>,
    context: &'a Context<'_>,
    evaluation: &ProgramEvaluation,
) -> Option<(&'a AbilityDefinition, &'a ModeDefinition, StackChoices)> {
    let (definition, mode, choices) = selected(query, context, evaluation.mode_ordinal?)?;
    (mode.program == evaluation.program).then_some((definition, mode, choices))
}

/// Find a single selected positive revealed-hand discard occurrence from the
/// authoritative selected modes. Repeated matching modes are ambiguous and
/// must not be reconstructed from an unqualified recipient choice.
pub(super) fn revealed_discard_position(
    query: RulesQuery<'_>,
    context: &Context<'_>,
) -> Result<Option<u32>, EngineFault> {
    let Some((definition, choices)) = invocation(query, context) else {
        return Ok(None);
    };
    if definition.mode_choice.is_none() {
        return Ok(None);
    }
    let mut found = None;
    for index in 0..choices.modes.len() {
        let ordinal = u32::try_from(index + 1).map_err(|_| EngineFault::AbilityProgram)?;
        let (_, mode, _) = selected(query, context, ordinal).ok_or(EngineFault::AbilityProgram)?;
        let (program, _) = query
            .pack
            .verified_program(mode.program)
            .ok_or(EngineFault::AbilityProgram)?;
        if crate::game::program_action::contains(
            &program.operations,
            vizier_rules::ActionKind::RevealHandSpellDiscardByChooser,
        ) && found.replace(ordinal).is_some()
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
    }
    first_revealed_discard_position(found)
}

// The printed reveal mode is first. Until an authenticated receipt records
// earlier completed modes, reconstructing a later occurrence could silently
// skip a committed effect or replay one with different targets.
fn first_revealed_discard_position(found: Option<u32>) -> Result<Option<u32>, EngineFault> {
    match found {
        None | Some(1) => Ok(found),
        Some(_) => Err(EngineFault::InvalidInFlightChoices),
    }
}

#[cfg(test)]
mod revealed_discard_position_tests {
    #[test]
    fn only_first_occurrence_rebuilds_without_prior_mode_receipt() {
        assert!(matches!(
            super::first_revealed_discard_position(None),
            Ok(None)
        ));
        assert!(matches!(
            super::first_revealed_discard_position(Some(1)),
            Ok(Some(1))
        ));
        assert!(super::first_revealed_discard_position(Some(2)).is_err());
        assert!(super::first_revealed_discard_position(Some(0)).is_err());
    }
}

pub(super) fn new(
    query: RulesQuery<'_>,
    context: &Context<'_>,
    ordinal: u32,
) -> Result<ProgramEvaluation, EngineFault> {
    let (definition, mode, choices) =
        selected(query, context, ordinal).ok_or(EngineFault::AbilityProgram)?;
    let mut local = definition.clone();
    local.targets.clone_from(&mode.targets);
    local.token_definitions.clone_from(&mode.token_definitions);
    let (program, report) = query
        .pack
        .verified_program(mode.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let parameters = match context {
        Context::Spell { object, spell, .. } => {
            crate::game::resolve::spell_mode_program_inputs_for_source(
                query.pack.catalog(),
                program,
                definition,
                &local,
                &choices,
                spell.controller,
                &crate::state::ObjectReference::Live(*object),
            )
        }
        Context::Inherent { .. } => return Err(EngineFault::AbilityProgram),
        Context::Ability(ability) => {
            let mut bound = (**ability).clone();
            bound.choices.clone_from(&choices);
            crate::game::triggers::stack_parameters(query, program, &local, &bound, &choices, None)
        }
    }
    .ok_or(EngineFault::ProgramEvaluation)?;
    Ok(ProgramEvaluation {
        caller: None,
        program: mode.program,
        splice_ordinal: None,
        mode_ordinal: Some(ordinal),
        completed_mode_credit: 0,
        clash_replenished_work: 0,
        completed_vote: None,
        entry_copy_answers: Vec::new(),
        awaits_discard_placement: false,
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
    if evaluation.splice_ordinal.is_some() {
        return super::splice::valid(query, context, evaluation);
    }
    match evaluation.mode_ordinal {
        None => {
            evaluation.program == context.program()
                && (first(query, context).is_none() || has_prefix(query, context))
        }
        Some(_) => selected_for_evaluation(query, context, evaluation).is_some(),
    }
}

pub(super) fn next(
    query: RulesQuery<'_>,
    context: &Context<'_>,
    evaluation: &ProgramEvaluation,
) -> Result<Option<ProgramEvaluation>, EngineFault> {
    let ordinal = match evaluation.mode_ordinal {
        Some(ordinal) => ordinal,
        None if has_prefix(query, context) => 0,
        None => return super::splice::next(query, context, evaluation),
    };
    let (_, choices) = invocation(query, context).ok_or(EngineFault::AbilityDefinition)?;
    let next = ordinal
        .checked_add(1)
        .filter(|next| *next as usize <= choices.modes.len())
        .map(|next| {
            let mut next = new(query, context, next)?;
            next.completed_mode_credit = evaluation
                .completed_mode_credit
                .checked_add(evaluation.continuation.state.remaining_work)
                .ok_or(EngineFault::ProgramEvaluation)?;
            Ok(next)
        })
        .transpose()?;
    if next.is_some() {
        Ok(next)
    } else {
        super::splice::next(query, context, evaluation)
    }
}

fn remaining_work_base(
    query: RulesQuery<'_>,
    object: ObjectId,
    evaluation: &ProgramEvaluation,
) -> Result<u64, EngineFault> {
    let mut remaining = evaluation
        .continuation
        .state
        .remaining_work
        .checked_add(evaluation.completed_mode_credit)
        .ok_or(EngineFault::ProgramEvaluation)?;
    // An event body has no modes, and its object can be newer than the
    // committed state.
    if evaluation.caller.is_some()
        || evaluation.continuation.cursor.complete && evaluation.requests.is_empty()
    {
        return Ok(remaining);
    }
    let context = Context::load(query, object)?;
    if let Some(ordinal) = evaluation
        .mode_ordinal
        .or_else(|| has_prefix(query, &context).then_some(0))
    {
        let (definition, choices) =
            invocation(query, &context).ok_or(EngineFault::AbilityDefinition)?;
        let modes = &definition
            .mode_choice
            .as_ref()
            .ok_or(EngineFault::AbilityDefinition)?
            .modes;
        for chosen in choices.modes.iter().skip(ordinal as usize) {
            let mode = modes
                .iter()
                .find(|mode| mode.ordinal == chosen.0)
                .ok_or(EngineFault::AbilityDefinition)?;
            let (_, report) = query
                .pack
                .verified_program(mode.program)
                .ok_or(EngineFault::AbilityProgram)?;
            remaining = remaining
                .checked_add(report.worst_case_work)
                .ok_or(EngineFault::ProgramEvaluation)?;
        }
    }
    Ok(remaining)
}

/// What the event of a triggered ability gives to the target tests of its
/// modes, as `AbilityTargetQueries` reads it elsewhere (rule 608.2b). A spell
/// has no event.
fn observation(
    query: RulesQuery<'_>,
    context: &Context<'_>,
    definition: &AbilityDefinition,
) -> crate::game::query::TargetObservation {
    match context {
        Context::Ability(ability) => {
            crate::game::query::TargetObservation::for_ability(definition, &ability.captured, query)
        }
        Context::Spell { .. } | Context::Inherent { .. } => {
            crate::game::query::TargetObservation::default()
        }
    }
}

pub(super) fn resume(
    query: RulesQuery<'_>,
    object: ObjectId,
    context: &Context<'_>,
    evaluation: &mut ProgramEvaluation,
    work: u64,
) -> Result<crate::game::evaluator::sequence::Chunk, EngineFault> {
    let (definition, mode, choices) =
        selected_for_evaluation(query, context, evaluation).ok_or(EngineFault::AbilityProgram)?;
    let (program, _) = query
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let source = context.source(query, object)?;
    let offset = evaluation
        .mode_ordinal
        .and_then(|ordinal| target_offset(query, context, ordinal))
        .ok_or(EngineFault::AbilityProgram)?;
    let mut chunk = evaluation
        .continuation
        .resume(
            &AbilityTargetQueries {
                observation: observation(query, context, definition),
                query,
                ability: definition.id,
                groups: &mode.targets,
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

pub(in crate::game) fn all_modal_targets_illegal(
    query: RulesQuery<'_>,
    object: ObjectId,
) -> Option<bool> {
    let context = Context::load(query, object).ok()?;
    all_targets_illegal(query, object, &context)
}

pub(super) fn all_targets_illegal(
    query: RulesQuery<'_>,
    object: ObjectId,
    context: &Context<'_>,
) -> Option<bool> {
    let (definition, choices) = invocation(query, context)?;
    definition.mode_choice.as_ref()?;
    if definition.chooses_modes_on_resolution() && choices.modes.is_empty() {
        return None;
    }
    if choices
        .target_groups
        .iter()
        .all(|group| group.targets.is_empty())
    {
        return Some(false);
    }
    let source = context.source(query, object).ok()?;
    for index in 0..choices.modes.len() {
        let (_, mode, local) = selected(query, context, u32::try_from(index + 1).ok()?)?;
        if local
            .target_groups
            .iter()
            .any(|group| !group.targets.is_empty())
            && !(AbilityTargetQueries {
                observation: observation(query, context, definition),
                query,
                ability: definition.id,
                groups: &mode.targets,
                choices: &local,
                source_controller: context.controller(),
                source: source.clone(),
                variables: Some(&local.variables),
                settled: super::settled::settled(
                    query,
                    object,
                    context,
                    target_offset(query, context, u32::try_from(index + 1).ok()?)?,
                ),
            })
            .all_selected_targets_illegal()
        {
            return Some(false);
        }
    }
    Some(true)
}

pub(in crate::game) fn mode_choices(
    choices: &StackChoices,
    offset: usize,
    count: usize,
) -> Option<StackChoices> {
    let end = offset.checked_add(count)?;
    let mut local = choices.clone();
    local.target_groups.clear();
    for group in &choices.target_groups {
        let index = usize::try_from(group.restriction.0).ok()?.checked_sub(1)?;
        if (offset..end).contains(&index) {
            let mut group = group.clone();
            group.restriction = TargetSpecId(u32::try_from(index - offset + 1).ok()?);
            local.target_groups.push(group);
        }
    }
    Some(local)
}

fn maximum_work_base(
    query: RulesQuery<'_>,
    context: &Context<'_>,
    evaluation: &ProgramEvaluation,
) -> Result<u64, EngineFault> {
    let (definition, choices) = invocation(query, context).ok_or(EngineFault::AbilityDefinition)?;
    if evaluation.mode_ordinal.is_none() {
        return query
            .pack
            .verified_program(evaluation.program)
            .map(|(_, report)| report.worst_case_work)
            .ok_or(EngineFault::AbilityProgram);
    }
    let modes = &definition
        .mode_choice
        .as_ref()
        .ok_or(EngineFault::AbilityDefinition)?
        .modes;
    choices.modes.iter().try_fold(0_u64, |total, chosen| {
        let mode = modes
            .iter()
            .find(|mode| mode.ordinal == chosen.0)
            .ok_or(EngineFault::AbilityDefinition)?;
        let (_, report) = query
            .pack
            .verified_program(mode.program)
            .ok_or(EngineFault::AbilityProgram)?;
        total
            .checked_add(report.worst_case_work)
            .ok_or(EngineFault::ProgramEvaluation)
    })
}

#[cfg(test)]
#[path = "resolution_modal_planeswalker_damage_tests.rs"]
pub(in crate::game) mod planeswalker_damage_tests;

#[cfg(test)]
#[path = "resolution_evaluation_modal_tests.rs"]
pub(in crate::game) mod tests;

pub(super) fn remaining_work(
    query: RulesQuery<'_>,
    object: ObjectId,
    evaluation: &ProgramEvaluation,
) -> Result<u64, EngineFault> {
    let remaining = remaining_work_base(query, object, evaluation)?;
    if evaluation.caller.is_some() {
        return Ok(remaining);
    }
    if !query.resolution_object(object).is_some_and(|value| matches!(&value.role, crate::state::ObjectRole::Spell(spell) if !spell.choices.splices().is_empty())) {
        return Ok(remaining);
    }
    let context = Context::load(query, object)?;
    remaining
        .checked_add(super::splice::added_work(
            query,
            &context,
            evaluation.splice_ordinal,
        )?)
        .ok_or(EngineFault::ProgramEvaluation)
}

pub(super) fn maximum_work(
    query: RulesQuery<'_>,
    context: &Context<'_>,
    evaluation: &ProgramEvaluation,
) -> Result<u64, EngineFault> {
    let initial;
    let host = if evaluation.splice_ordinal.is_some() {
        initial = context.new_evaluation(query)?;
        &initial
    } else {
        evaluation
    };
    maximum_work_base(query, context, host)?
        .checked_add(super::splice::added_work(query, context, None)?)
        .ok_or(EngineFault::ProgramEvaluation)
}
