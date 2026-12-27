//! Export completed ballot counts and their ordered voters to the typed IR.
use crate::game::EngineFault;
use crate::state::{EvaluationValue, ProgramEvaluation, VoteChoice};
use vizier_core::PlayerId;
use vizier_engine::voting::Voting;
use vizier_rules::{
    TALLIED_PLAYERS_CAPTURE, VOTE_FIRST_COUNT_CAPTURE, VOTE_FIRST_VOTERS_CAPTURE,
    VOTE_SECOND_COUNT_CAPTURE, VOTE_SECOND_VOTERS_CAPTURE,
};

/// The count of an option holds each vote for it, also of a voter who left
/// (rule 800.4i). Its set of voters holds the players who can be asked.
pub(in crate::game::resolution_evaluation) fn per_option(
    engine: &crate::game::MagicEngine,
    (ballots, present): (&Voting<PlayerId, VoteChoice>, &Voting<PlayerId, VoteChoice>),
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
        let voters_of = |ballots: &Voting<PlayerId, VoteChoice>| {
            ballots
                .voters_for(&VoteChoice::Option(option))
                .map(|voters| voters.into_iter().copied().collect::<Vec<_>>())
                .map_err(|_| EngineFault::InvalidInFlightChoices)
        };
        let count = voters_of(ballots)?.len();
        let voters = voters_of(present)?;
        let captures = &mut evaluation.continuation.state.captures;
        if program
            .captures
            .iter()
            .any(|capture| capture.tag == count_tag)
        {
            captures.insert(
                count_tag,
                EvaluationValue::Int(
                    i64::try_from(count).map_err(|_| EngineFault::InvalidInFlightChoices)?,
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

/// The number of each voter, the highest and the lowest of them and who chose
/// each of those. The highest takes the captures of the first option and the
/// lowest those of the second one. Linear in the sum of the numbers.
pub(in crate::game::resolution_evaluation) fn extremes(
    engine: &crate::game::MagicEngine,
    ballots: &Voting<PlayerId, VoteChoice>,
    evaluation: &mut ProgramEvaluation,
) -> Result<(), EngineFault> {
    let program = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?
        .0;
    let mut numbers = Vec::new();
    for (voter, answer) in ballots.ballots() {
        let Some(VoteChoice::Option(number)) = answer else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        numbers.push((*voter, *number));
    }
    // Each voter once for each unit of their number, so that a count of one
    // player in this list is the number that they chose.
    if program
        .captures
        .iter()
        .any(|capture| capture.tag == TALLIED_PLAYERS_CAPTURE)
    {
        let tally = numbers
            .iter()
            .flat_map(|(voter, number)| std::iter::repeat_n(*voter, usize::from(*number)))
            .collect();
        evaluation
            .continuation
            .state
            .captures
            .insert(TALLIED_PLAYERS_CAPTURE, EvaluationValue::PlayerSet(tally));
    }
    let highest = numbers.iter().map(|(_, number)| *number).max();
    let lowest = numbers.iter().map(|(_, number)| *number).min();
    for (extreme, voters_tag, count_tag) in [
        (highest, VOTE_FIRST_VOTERS_CAPTURE, VOTE_FIRST_COUNT_CAPTURE),
        (
            lowest,
            VOTE_SECOND_VOTERS_CAPTURE,
            VOTE_SECOND_COUNT_CAPTURE,
        ),
    ] {
        let captures = &mut evaluation.continuation.state.captures;
        if program.captures.iter().any(|c| c.tag == count_tag) {
            captures.insert(
                count_tag,
                EvaluationValue::Int(i64::from(extreme.unwrap_or_default())),
            );
        }
        if program.captures.iter().any(|c| c.tag == voters_tag) {
            let voters = numbers
                .iter()
                .filter(|(_, number)| Some(*number) == extreme)
                .map(|(voter, _)| *voter)
                .collect();
            captures.insert(voters_tag, EvaluationValue::PlayerSet(voters));
        }
    }
    Ok(())
}

/// Each player once for each vote that they received, so that a count of one
/// player in this list is their votes. Linear in the ballots.
pub(in crate::game::resolution_evaluation) fn votes_received(
    engine: &crate::game::MagicEngine,
    ballots: &Voting<PlayerId, VoteChoice>,
    evaluation: &mut ProgramEvaluation,
) -> Result<(), EngineFault> {
    let program = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?
        .0;
    if !program
        .captures
        .iter()
        .any(|capture| capture.tag == TALLIED_PLAYERS_CAPTURE)
    {
        return Ok(());
    }
    let mut named = Vec::new();
    for (_, answer) in ballots.ballots() {
        let Some(VoteChoice::Option(player)) = answer else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        named.push(PlayerId(u32::from(*player)));
    }
    evaluation
        .continuation
        .state
        .captures
        .insert(TALLIED_PLAYERS_CAPTURE, EvaluationValue::PlayerSet(named));
    Ok(())
}

/// How many ballots named an object. An empty ballot is no vote (rule
/// 701.38), and a vote for an object that left stays one.
pub(in crate::game::resolution_evaluation) fn cast_count(
    engine: &crate::game::MagicEngine,
    ballots: &Voting<PlayerId, VoteChoice>,
    evaluation: &mut ProgramEvaluation,
) -> Result<(), EngineFault> {
    let program = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?
        .0;
    if !program
        .captures
        .iter()
        .any(|capture| capture.tag == VOTE_FIRST_COUNT_CAPTURE)
    {
        return Ok(());
    }
    let cast = ballots
        .ballots()
        .filter(|(_, answer)| matches!(answer, Some(VoteChoice::Object(_))))
        .count();
    evaluation.continuation.state.captures.insert(
        VOTE_FIRST_COUNT_CAPTURE,
        EvaluationValue::Int(i64::try_from(cast).map_err(|_| EngineFault::InvalidInFlightChoices)?),
    );
    Ok(())
}
