//! A public answer per completed visit (rules 101.4 and 608.2d). Store the
//! ordered choices in resolution progress as typed answers. Matching objects
//! do not identify the answers when choices repeat or no object matches.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::PlayerId;
use vizier_rules::{
    GATHERED_COLORS_CAPTURE as COLORS, GATHERED_CREATURE_TYPES_CAPTURE as TYPES, ScalarChoiceKind,
    choice_prefix::StagedChoice,
};

use crate::game::{EngineFault, MagicEngine};
use crate::state::{Color, DecisionValue, EvaluationValue, ProgramEvaluation};

/// The capture travels in the answers, ahead of any later scalar decisions,
/// so it has no entry in the list of recorded objects and numbers.
fn take(staged: &mut StagedChoice) -> Option<u16> {
    let index = staged
        .kept_captures
        .iter()
        .position(|tag| matches!(*tag, TYPES | COLORS))?;
    Some(staged.kept_captures.remove(index))
}

fn completed(engine: &MagicEngine, visit: Option<u32>) -> Option<usize> {
    let players = engine.rules_query().players_in_apnap_order_iter().count();
    if let Some(visit) = visit {
        usize::try_from(visit).ok().filter(|index| *index < players)
    } else {
        Some(players)
    }
}

fn answers(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    tag: u16,
) -> Option<Vec<DecisionValue>> {
    let Some(value) = evaluation.continuation.state.captures.get(&tag) else {
        return Some(Vec::new());
    };
    if tag == COLORS {
        let EvaluationValue::PlayerColors(colors) = value else {
            return None;
        };
        return Some(colors.iter().copied().map(DecisionValue::Color).collect());
    }
    let EvaluationValue::CreatureTypes(ids) = value else {
        return None;
    };
    if !ids.iter().all(|id| engine.pack.creature_types.contains(id)) {
        return None;
    }
    Some(
        ids.iter()
            .copied()
            .map(DecisionValue::CreatureType)
            .collect(),
    )
}

pub(super) fn record(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    staged: &mut StagedChoice,
    visit: Option<u32>,
) -> Option<Vec<DecisionValue>> {
    let Some(tag) = take(staged) else {
        return Some(Vec::new());
    };
    let values = answers(engine, evaluation, tag)?;
    (values.len() == completed(engine, visit)?).then_some(values)
}

pub(super) fn restore<'a>(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    staged: &mut StagedChoice,
    visit: Option<u32>,
    answers: &'a [DecisionValue],
) -> Result<&'a [DecisionValue], EngineFault> {
    let Some(tag) = take(staged) else {
        return Ok(answers);
    };
    let invalid = EngineFault::InvalidInFlightChoices;
    let (completed, rest) = answers
        .split_at_checked(completed(engine, visit).ok_or(invalid)?)
        .ok_or(invalid)?;
    if rest.len() != staged.answers.len() {
        return Err(invalid);
    }
    if completed.is_empty() {
        return Ok(rest);
    }
    let value = if tag == COLORS {
        let mut colors = Vec::with_capacity(completed.len());
        for answer in completed {
            let DecisionValue::Color(color) = answer else {
                return Err(invalid);
            };
            colors.push(*color);
        }
        EvaluationValue::PlayerColors(colors)
    } else {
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
        EvaluationValue::CreatureTypes(ids)
    };
    evaluation.continuation.state.captures.insert(tag, value);
    Ok(rest)
}

/// A checkpoint must retain exactly the preceding answers and the original
/// APNAP order. A later participant may repeat any preceding choice.
pub(super) fn validate_visit(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    player: PlayerId,
    domain: ScalarChoiceKind,
) -> Result<(), EngineFault> {
    let invalid = EngineFault::InvalidInFlightChoices;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(invalid)?;
    let Some(capture) = program
        .captures
        .iter()
        .find(|capture| matches!(capture.tag, TYPES | COLORS))
    else {
        return Ok(());
    };
    if public_domain(program) != Some(domain) {
        return Err(invalid);
    }
    let ids = answers(engine, evaluation, capture.tag).ok_or(invalid)?;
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
    {
        return Err(invalid);
    }
    Ok(())
}

/// Only a full public domain before any effect can be exported to an observer.
fn public_domain(program: &vizier_rules::Program) -> Option<ScalarChoiceKind> {
    if !program
        .operations
        .iter()
        .take_while(|op| !matches!(op, vizier_rules::Operation::ForEach { .. }))
        .all(vizier_rules::choice_prefix::read_only)
    {
        return None;
    }
    if vizier_rules::choice_prefix::gathers_creature_types(program) {
        Some(ScalarChoiceKind::CreatureType)
    } else if vizier_rules::choice_prefix::gathers_colors(program) {
        Some(ScalarChoiceKind::Color)
    } else {
        None
    }
}

pub(in crate::game) fn public_visit(engine: &MagicEngine, evaluation: &ProgramEvaluation) -> bool {
    let Some((program, _)) = engine.pack.verified_program(evaluation.program) else {
        return false;
    };
    matches!(evaluation.requests.front(), Some(crate::state::EvaluationRequest::ValueChoice(request))
        if public_domain(program) == Some(request.domain))
        && evaluation.continuation.cursor.frames.len() == 1
        && evaluation.continuation.cursor.frames[0].iteration.is_some()
}

fn apnap(graph: &crate::SemanticReferenceGraph) -> Option<Vec<PlayerId>> {
    let ring = &graph.topology.player_ring;
    let first = ring
        .iter()
        .position(|player| *player == graph.turn.player.id())?;
    Some(
        ring[first..]
            .iter()
            .chain(&ring[..first])
            .copied()
            .filter(|player| {
                graph.players.iter().any(|row| {
                    row.id == *player && row.participation == crate::SemanticParticipation::Playing
                })
            })
            .collect(),
    )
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
        SemanticValueChoiceSubject::Spell(handle) | SemanticValueChoiceSubject::Ability(handle) => {
            handle
        }
    };
    let Some(visit) = progress.visit.and_then(|visit| usize::try_from(visit).ok()) else {
        return false;
    };
    let Some(players) = apnap(graph) else {
        return false;
    };
    let chooser = players.get(visit);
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
        && (pending
            .candidates
            .iter()
            .all(|value| matches!(value, DecisionValue::CreatureType(_)))
            || Color::ALL
                .into_iter()
                .map(DecisionValue::Color)
                .eq(pending.candidates.iter().copied()))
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
    let definition = match pending.subject {
        crate::SemanticValueChoiceSubject::Spell(handle) => graph
            .stack
            .iter()
            .find(|entry| entry.object == handle)
            .and_then(|entry| entry.spell.as_ref())
            .and_then(|row| row.representation.card_definition())
            .and_then(|card| pack.spell_ability_definition(card)),
        crate::SemanticValueChoiceSubject::Ability(handle) => graph
            .stack
            .iter()
            .find(|entry| entry.object == handle && entry.spell.is_none())
            .and_then(|entry| entry.references.triggered.as_ref())
            .and_then(|trigger| pack.catalog().ability(trigger.definition)),
    };
    let domain = definition
        .and_then(|ability| ability.programs.resolution)
        .and_then(|id| pack.catalog().program(id))
        .and_then(public_domain);
    public_wait(graph)
        && ((domain == Some(ScalarChoiceKind::CreatureType)
            && pack
                .creature_types
                .iter()
                .copied()
                .map(DecisionValue::CreatureType)
                .eq(pending.candidates.iter().copied()))
            || (domain == Some(ScalarChoiceKind::Color)
                && Color::ALL
                    .into_iter()
                    .map(DecisionValue::Color)
                    .eq(pending.candidates.iter().copied())))
}

#[path = "resolution_evaluation_public_piles.rs"]
pub(in crate::game) mod piles;
