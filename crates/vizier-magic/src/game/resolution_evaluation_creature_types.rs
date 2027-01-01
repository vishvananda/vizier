//! A public answer per completed visit (rules 101.4 and 608.2d). Store the
//! ordered choices in resolution progress as typed answers. Matching objects
//! do not identify the answers when choices repeat or no object matches.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::SubtypeId;
use vizier_core::PlayerId;
use vizier_rules::{GATHERED_CREATURE_TYPES_CAPTURE as TYPES, choice_prefix::StagedChoice};

use crate::game::{EngineFault, MagicEngine};
use crate::state::{DecisionValue, EvaluationValue, ProgramEvaluation};

/// The capture travels in the answers, ahead of any later scalar decisions,
/// so it has no entry in the list of recorded objects and numbers.
fn take(staged: &mut StagedChoice) -> bool {
    let Some(index) = staged.kept_captures.iter().position(|tag| *tag == TYPES) else {
        return false;
    };
    staged.kept_captures.remove(index);
    true
}

fn completed(engine: &MagicEngine, visit: Option<u32>) -> Option<usize> {
    let players = engine.rules_query().players_in_apnap_order_iter().count();
    if let Some(visit) = visit {
        usize::try_from(visit).ok().filter(|index| *index < players)
    } else {
        Some(players)
    }
}

fn answers(evaluation: &ProgramEvaluation) -> Option<&[SubtypeId]> {
    let Some(value) = evaluation.continuation.state.captures.get(&TYPES) else {
        return Some(&[]);
    };
    let EvaluationValue::CreatureTypes(ids) = value else {
        return None;
    };
    Some(ids)
}

pub(super) fn record(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    staged: &mut StagedChoice,
    visit: Option<u32>,
) -> Option<Vec<DecisionValue>> {
    if !take(staged) {
        return Some(Vec::new());
    }
    let ids = answers(evaluation)?;
    if ids.len() != completed(engine, visit)?
        || !ids.iter().all(|id| engine.pack.creature_types.contains(id))
    {
        return None;
    }
    Some(
        ids.iter()
            .copied()
            .map(DecisionValue::CreatureType)
            .collect(),
    )
}

pub(super) fn restore<'a>(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    staged: &mut StagedChoice,
    visit: Option<u32>,
    answers: &'a [DecisionValue],
) -> Result<&'a [DecisionValue], EngineFault> {
    if !take(staged) {
        return Ok(answers);
    }
    let invalid = EngineFault::InvalidInFlightChoices;
    let (completed, rest) = answers
        .split_at_checked(completed(engine, visit).ok_or(invalid)?)
        .ok_or(invalid)?;
    if rest.len() != staged.answers.len() {
        return Err(invalid);
    }
    let mut ids = Vec::with_capacity(completed.len());
    for answer in completed {
        let DecisionValue::CreatureType(id) = answer else {
            return Err(invalid);
        };
        if !engine.pack.creature_types.contains(id) {
            return Err(invalid);
        }
        ids.push(*id);
    }
    if !ids.is_empty() {
        evaluation
            .continuation
            .state
            .captures
            .insert(TYPES, EvaluationValue::CreatureTypes(ids));
    }
    Ok(rest)
}

/// A checkpoint must retain exactly the preceding answers and the original
/// APNAP order. A later participant may repeat any preceding choice.
pub(super) fn validate_visit(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    player: PlayerId,
) -> Result<(), EngineFault> {
    let invalid = EngineFault::InvalidInFlightChoices;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(invalid)?;
    if !program.captures.iter().any(|capture| capture.tag == TYPES) {
        return Ok(());
    }
    if !public_program(program) {
        return Err(invalid);
    }
    let ids = answers(evaluation).ok_or(invalid)?;
    let iteration = evaluation
        .continuation
        .cursor
        .frames
        .iter()
        .find_map(|frame| frame.iteration.as_ref())
        .ok_or(invalid)?;
    if usize::try_from(iteration.next).ok() != Some(ids.len() + 1)
        || iteration.values.get(ids.len()) != Some(&EvaluationValue::Player(player))
        || !engine
            .rules_query()
            .players_in_apnap_order_iter()
            .map(EvaluationValue::Player)
            .eq(iteration.values.iter().cloned())
        || !ids.iter().all(|id| engine.pack.creature_types.contains(id))
    {
        return Err(invalid);
    }
    Ok(())
}

/// The observer may only retain a public spell decision over the entire
/// type domain. Recheck the verified program, independently of wire values.
fn public_program(program: &vizier_rules::Program) -> bool {
    vizier_rules::choice_prefix::gathers_creature_types(program)
        && program
            .operations
            .iter()
            .take_while(|op| !matches!(op, vizier_rules::Operation::ForEach { .. }))
            .all(vizier_rules::choice_prefix::read_only)
}

pub(in crate::game) fn public_visit(engine: &MagicEngine, evaluation: &ProgramEvaluation) -> bool {
    let Some((program, _)) = engine.pack.verified_program(evaluation.program) else {
        return false;
    };
    matches!(evaluation.requests.front(), Some(crate::state::EvaluationRequest::ValueChoice(request))
        if request.domain == vizier_rules::ScalarChoiceKind::CreatureType)
        && public_program(program)
        && evaluation.continuation.cursor.frames.len() == 1
        && evaluation.continuation.cursor.frames[0].iteration.is_some()
}

/// No secret answer or candidate is encoded here. This is a wait for a
/// public choice, with no action binding for the observer.
pub(in crate::game) fn public_wait(graph: &crate::SemanticReferenceGraph) -> bool {
    use crate::{SemanticObjectReference, SemanticResolvingReference, SemanticValueChoiceSubject};
    let (Some(pending), Some(progress), Some(control)) = (
        &graph.pending_value_choice,
        &graph.resolution_progress,
        graph.decision_control,
    ) else {
        return false;
    };
    let handle = match pending.subject {
        SemanticValueChoiceSubject::Spell(handle) => handle,
        SemanticValueChoiceSubject::Ability(_) => return false,
    };
    let Some(visit) = progress.visit.and_then(|visit| usize::try_from(visit).ok()) else {
        return false;
    };
    let ring = &graph.topology.player_ring;
    let Some(first) = ring
        .iter()
        .position(|player| *player == graph.turn.player.id())
    else {
        return false;
    };
    let chooser = ring[first..]
        .iter()
        .chain(&ring[..first])
        .filter(|player| {
            graph.players.iter().any(|row| {
                row.id == **player && row.participation == crate::SemanticParticipation::Playing
            })
        })
        .nth(visit);
    control.subject == pending.decision_player
        && chooser == Some(&pending.decision_player)
        && graph.resolving
            == Some(SemanticResolvingReference::Object(
                SemanticObjectReference::Present(handle),
            ))
        && pending.committed_prefix
        && pending.prior.is_empty()
        && pending.historical_queries.is_empty()
        && pending.player_iteration.is_none()
        && pending.time_travel.is_none()
        && pending.counter_adjustments.is_none()
        && pending.counter_choice.is_none()
        && pending.called_coin_wins.is_none()
        && progress.wait == 0
        && progress.answers.len() == visit
        && progress.selections.is_empty()
        && progress.values.is_empty()
        && !pending.candidates.is_empty()
        && pending
            .candidates
            .iter()
            .all(|value| matches!(value, DecisionValue::CreatureType(_)))
        && progress
            .answers
            .iter()
            .all(|value| pending.candidates.contains(value))
}

pub(in crate::game) fn pinned(
    graph: &crate::SemanticReferenceGraph,
    pack: &crate::CardPack,
) -> bool {
    let Some(pending) = &graph.pending_value_choice else {
        return false;
    };
    let handle = match pending.subject {
        crate::SemanticValueChoiceSubject::Spell(handle) => handle,
        crate::SemanticValueChoiceSubject::Ability(_) => return false,
    };
    public_wait(graph)
        && graph
            .stack
            .iter()
            .find(|entry| entry.object == handle)
            .and_then(|entry| entry.spell.as_ref())
            .and_then(|row| row.representation.card_definition())
            .and_then(|card| pack.spell_ability_definition(card))
            .and_then(|definition| definition.programs.resolution)
            .and_then(|id| pack.catalog().program(id))
            .is_some_and(public_program)
        && pack
            .creature_types
            .iter()
            .copied()
            .map(DecisionValue::CreatureType)
            .eq(pending.candidates.iter().copied())
}
