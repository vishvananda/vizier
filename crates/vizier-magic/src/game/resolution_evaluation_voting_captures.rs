//! Export completed ballot counts and their ordered voters to the typed IR.
use crate::game::EngineFault;
use crate::state::{EvaluationValue, ProgramEvaluation, VoteChoice};
use vizier_core::PlayerId;
use vizier_engine::voting::Voting;
use vizier_rules::{
    VOTE_FIRST_COUNT_CAPTURE, VOTE_FIRST_VOTERS_CAPTURE, VOTE_SECOND_COUNT_CAPTURE,
    VOTE_SECOND_VOTERS_CAPTURE,
};

pub(in crate::game::resolution_evaluation) fn per_option(
    engine: &crate::game::MagicEngine,
    ballots: &Voting<PlayerId, VoteChoice>,
    evaluation: &mut ProgramEvaluation,
) -> Result<(), EngineFault> {
    let program = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?
        .0;
    for (option, voters_tag, count_tag) in [
        (0, VOTE_FIRST_VOTERS_CAPTURE, VOTE_FIRST_COUNT_CAPTURE),
        (1, VOTE_SECOND_VOTERS_CAPTURE, VOTE_SECOND_COUNT_CAPTURE),
    ] {
        let voters: Vec<_> = ballots
            .voters_for(&VoteChoice::Option(option))
            .map_err(|_| EngineFault::InvalidInFlightChoices)?
            .into_iter()
            .copied()
            .collect();
        let captures = &mut evaluation.continuation.state.captures;
        if program
            .captures
            .iter()
            .any(|capture| capture.tag == count_tag)
        {
            captures.insert(
                count_tag,
                EvaluationValue::Int(
                    i64::try_from(voters.len()).map_err(|_| EngineFault::InvalidInFlightChoices)?,
                ),
            );
        }
        if program
            .captures
            .iter()
            .any(|capture| capture.tag == voters_tag)
        {
            captures.insert(voters_tag, EvaluationValue::PlayerSet(voters));
        }
    }
    Ok(())
}
