//! Another player leaves while a question waits that the resolving
//! instruction cannot ask a second time (rule 800.4a). The departure commits
//! and the same question is asked again, on the state without the player.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::{ObjectId, PlayerId};

use crate::game::command::faulted;
use crate::game::command::{BoundaryPlan, ResolutionAnswers, ResolutionDecision};
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, DevourEntry, EvaluationRequest, MagicEventKind, ProgramEvaluation, RuleTag,
    RulesSource,
};

enum Kept {
    /// The discovered card is exiled already (rule 701.57a). The instruction
    /// would exile more cards and lose the offer.
    Discover,
    /// A permanent spell asks what it takes as it enters, or whether an
    /// opponent pays its tribute. It asks before it starts to resolve and has
    /// no program that could ask again.
    SpellEntry,
    /// The drawn card is in the hand and its miracle reveal is asked in the
    /// middle of the draws, which must not run again (rule 702.94a).
    Reveal,
    /// The "may" of an ability is asked before the ability starts to resolve
    /// (rule 603.5), and the answer starts it.
    UnstartedMay,
}

fn kept(engine: &MagicEngine, cursor: &InFlightAction) -> Option<Kept> {
    if cursor.evaluation.is_none() {
        let InFlightSubject::ResolutionAbility(object) = cursor.subject else {
            return None;
        };
        return (engine.active_flow().stack.resolving.is_none()
            && crate::game::optional_resolution::is_pending(engine, object))
        .then_some(Kept::UnstartedMay);
    }
    let request = cursor.evaluation.as_ref()?.requests.front()?;
    if super::discover::instruction(engine).is_some() {
        return matches!(cursor.stage, InFlightStage::ObjectChoice { .. })
            .then_some(Kept::Discover);
    }
    if matches!(request, EvaluationRequest::MiracleReveal { .. }) {
        return Some(Kept::Reveal);
    }
    let InFlightSubject::ResolutionSpell(object) = cursor.subject else {
        return None;
    };
    let entry = if let EvaluationRequest::EntryDevour(devour) = request {
        matches!(devour.entry, DevourEntry::Spell { .. })
    } else if let EvaluationRequest::EntryInteger(tribute) = request {
        crate::game::tribute::is_spell_request(engine, object, tribute)
    } else {
        false
    };
    entry.then_some(Kept::SpellEntry)
}

/// `None` is another wait, or a departure that ends the question: of the
/// asked player or of the controller of the resolving object. Work: one
/// staged departure.
pub(super) fn reask(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
) -> Option<MagicOutcome> {
    let cursor = engine.in_flight.as_ref()?;
    let wait = kept(engine, cursor)?;
    let object = engine
        .active_flow()
        .stack
        .live_resolving()
        .unwrap_or_else(|| cursor.subject.object());
    if cursor.decision_player == meta.player
        || engine.rules_query().controller(object) == Some(meta.player)
        || cursor.address != engine.state.active_flow_address()
    {
        return None;
    }
    let cursor = cursor.clone();
    let mut evaluation = cursor.evaluation.clone();
    if let Some(evaluation) = &mut evaluation {
        forget_departed(engine, evaluation, meta.player);
    }
    Some(match wait {
        Kept::Discover | Kept::Reveal => {
            resolving_again(engine, meta, departure, object, &cursor, evaluation)
        }
        Kept::SpellEntry | Kept::UnstartedMay => {
            ask_unstarted_again(engine, meta, departure, cursor, evaluation)
        }
    })
}

/// What was taken before and left with the player is taken no more.
fn forget_departed(engine: &MagicEngine, evaluation: &mut ProgramEvaluation, leaving: PlayerId) {
    if let Some(EvaluationRequest::EntryDevour(request)) = evaluation.requests.front_mut() {
        for answer in &mut request.answers {
            answer.retain(|object| engine.owner(*object) != Some(leaving));
        }
    }
}

/// The object resolves already, so the question stays in its resolution. A
/// discovered card is offered from what can still be cast.
fn resolving_again(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
    object: ObjectId,
    cursor: &InFlightAction,
    evaluation: Option<ProgramEvaluation>,
) -> MagicOutcome {
    let mut plan: BoundaryPlan = super::resolution_prefix(engine, object);
    plan.before.extend_from_slice(departure);
    let stage = if matches!(cursor.stage, InFlightStage::ObjectChoice { .. }) {
        let cause = CauseRef::Command(meta.command_id);
        let candidates = super::departure::preview_departure(engine, object, cause, &plan)
            .and_then(|state| {
                engine.query_staged_state(state, |view| {
                    crate::game::cascade::current_candidates(view, object)
                        .ok_or(EngineFault::ProgramEvaluation)
                })
            });
        match candidates {
            Ok(candidates) => InFlightStage::ObjectChoice {
                candidates,
                chosen: Vec::new(),
            },
            Err(error) => return faulted(error),
        }
    } else {
        cursor.stage.clone()
    };
    let decision = ResolutionDecision {
        subject: cursor.subject,
        player: cursor.decision_player,
        stage,
        mana_abilities: Vec::new(),
        special_mana: Vec::new(),
        answers: ResolutionAnswers::from_cursor(cursor),
        evaluation,
    };
    engine.commit_resolution_pause(meta, RulesSource::Rule(RuleTag(104)), plan, decision)
}

/// Nothing resolves yet, so the departure commits by itself and the same
/// question opens on the new state.
fn ask_unstarted_again(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
    cursor: InFlightAction,
    evaluation: Option<ProgramEvaluation>,
) -> MagicOutcome {
    let interrupted = engine.in_flight.take();
    let committed = engine.commit(meta, RulesSource::Rule(RuleTag(104)), departure.to_vec());
    if committed.refused() {
        engine.in_flight = interrupted;
        return committed;
    }
    // The question now belongs to the concession, which records it.
    let mut meta = meta;
    meta.base_revision = engine.state.revision;
    match reopened(engine, meta, cursor, evaluation) {
        Ok(outcome) => outcome,
        Err(error) => faulted(error),
    }
}

fn reopened(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    cursor: InFlightAction,
    mut evaluation: Option<ProgramEvaluation>,
) -> Result<MagicOutcome, EngineFault> {
    let mut stage = cursor.stage;
    if let Some(waiting) = evaluation.take() {
        // The entry of a tribute is planned after the boundary that asks, with
        // the answers that were given.
        let waiting = super::entry_integer::departed::replayed(engine, cursor.subject, waiting)?;
        if let Some(EvaluationRequest::EntryDevour(request)) = waiting.requests.front() {
            let (_, group) = super::devour::current(engine, cursor.subject.object(), request)?
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            stage = InFlightStage::ObjectGroupChoice {
                source: group.source,
                kind: group.kind,
                minimum: group.minimum,
                maximum: group.maximum,
                ordered: group.ordered,
                candidates: group.candidates,
            };
        }
        evaluation = Some(waiting);
    }
    let mut next = InFlightAction::after_boundary(
        &engine.state,
        meta,
        cursor.subject,
        cursor.decision_player,
        stage,
    )?;
    next.evaluation = evaluation;
    next.refresh_hash();
    engine.in_flight = Some(next);
    engine
        .pending_object_group_decision()
        .map(MagicOutcome::SuspendedObjectGroup)
        .or_else(|| {
            engine
                .pending_object_choice_decision()
                .map(MagicOutcome::SuspendedObjectChoice)
        })
        .or_else(|| {
            engine
                .pending_variable_decision()
                .map(MagicOutcome::SuspendedVariables)
        })
        .or_else(|| engine.pending_entry_value_decision())
        .ok_or(EngineFault::InvalidInFlightCursor)
}
