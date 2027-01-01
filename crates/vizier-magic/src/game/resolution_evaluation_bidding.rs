//! A public bid is a number, not a life payment. Only the subsequent
//! instructions consume the winning player and amount.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::Step;
use crate::game::command::{faulted, rejected};
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::{CommandRejection, EngineFault, MagicEngine, MagicOutcome, PendingVariable};
use crate::state::{
    BidAction, BidPosition, BidTurn, BiddingInstruction, CauseRef, EvaluationRequest,
    EvaluationValue, ProgramEvaluation, StackChoices, VariableId,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{WINNING_BID_CAPTURE, WINNING_BIDDER_CAPTURE};

const INVALID: EngineFault = EngineFault::InvalidInFlightCursor;

pub(in crate::game) fn request(cursor: &InFlightAction) -> Option<&BiddingInstruction> {
    let EvaluationRequest::Bidding(bid) = cursor.evaluation.as_ref()?.requests.front()? else {
        return None;
    };
    Some(bid)
}

pub(in crate::game) fn pending(engine: &MagicEngine) -> Option<&BiddingInstruction> {
    request(engine.in_flight.as_ref()?)
}

fn position(
    engine: &MagicEngine,
    bid: &BiddingInstruction,
) -> Result<BidPosition<PlayerId>, EngineFault> {
    let query = engine.rules_query();
    bid.position(&query.active_game().player_ring, |player| {
        query.player_is_playing(player)
    })
    .ok_or(INVALID)
}

pub(in crate::game) fn variable(minimum: i64) -> PendingVariable {
    PendingVariable::interval(VariableId(0), minimum.into(), i64::MAX.into())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
) -> Result<Step, EngineFault> {
    let Some(EvaluationRequest::Bidding(bid)) = evaluation.requests.front() else {
        return Err(INVALID);
    };
    let decision = match position(view, bid)? {
        BidPosition::Ask { player, minimum } => Some((
            player,
            InFlightStage::Variables {
                variables: vec![variable(minimum)],
                choices: StackChoices::default(),
            },
        )),
        BidPosition::Won { player, amount } => {
            evaluation.requests.pop_front();
            let captures = &mut evaluation.continuation.state.captures;
            captures.insert(WINNING_BIDDER_CAPTURE, EvaluationValue::Player(player));
            captures.insert(WINNING_BID_CAPTURE, EvaluationValue::Int(amount));
            None
        }
    };
    let (state, initial, events) =
        super::stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
    Ok(Step {
        state,
        initial,
        events,
        decision,
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    progress: &BiddingInstruction,
) -> Result<ProgramEvaluation, EngineFault> {
    let mut evaluation = super::request_prefix::rebuild_bidding(engine, object)?;
    let Some(EvaluationRequest::Bidding(bid)) = evaluation.requests.front_mut() else {
        return Err(INVALID);
    };
    if bid.controller != progress.controller
        || bid.fixed_zero != progress.fixed_zero
        || !matches!(position(engine, progress)?, BidPosition::Ask { .. })
    {
        return Err(INVALID);
    }
    bid.turns.clone_from(&progress.turns);
    Ok(evaluation)
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    evaluation: &ProgramEvaluation,
) -> Result<(), EngineFault> {
    let InFlightSubject::ResolutionAbility(object) = cursor.subject else {
        return Err(INVALID);
    };
    let progress = request(cursor).ok_or(INVALID)?;
    let BidPosition::Ask { player, minimum } = position(engine, progress)? else {
        return Err(INVALID);
    };
    let expected = rebuild(engine, object, progress)?;
    if !super::same_read(engine, &expected, evaluation)
        || cursor.decision_player != player
        || !matches!(&cursor.stage, InFlightStage::Variables { variables, choices }
            if variables.as_slice() == [variable(minimum)] && *choices == StackChoices::default())
    {
        return Err(INVALID);
    }
    Ok(())
}

/// The common variable command has already checked its transaction,
/// authority, decision id, revision and assignment against the public range.
pub(in crate::game) fn answer(
    engine: &mut MagicEngine,
    cursor: &InFlightAction,
    amount: Option<i64>,
) -> MagicOutcome {
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return faulted(INVALID);
    };
    if let Err(error) = validate(engine, cursor, &evaluation) {
        return faulted(error);
    }
    let Some(EvaluationRequest::Bidding(bid)) = evaluation.requests.front_mut() else {
        return faulted(INVALID);
    };
    bid.turns.push(BidTurn {
        player: cursor.decision_player,
        action: amount.map_or(BidAction::Pass, BidAction::Offer),
    });
    if position(engine, bid).is_err() {
        return rejected(CommandRejection::IllegalVariableDecision);
    }
    super::run(
        engine,
        cursor.meta,
        cursor.subject.object(),
        evaluation,
        None,
    )
}
