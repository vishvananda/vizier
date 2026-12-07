//! Completed ballots are public; their current payoff uses the issued chooser.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{Wired, invalid};
use vizier_magic::{SemanticVotingPayoff, VotingPayoffStage};
use vizier_protocol::vizier::recipient::v1 as proto;

fn validate(value: &SemanticVotingPayoff) -> Wired<()> {
    if value.voters.is_empty()
        || value.voters.len() != value.answers.len()
        || value.voters.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || value.answers.iter().any(|answer| *answer > 1)
        || value
            .voters
            .iter()
            .enumerate()
            .any(|(i, v)| value.voters[..i].contains(v))
        || value.index as usize >= value.voters.len()
    {
        return Err(invalid("graph.voting_payoff"));
    }
    Ok(())
}
pub(super) fn encode(value: &SemanticVotingPayoff) -> Wired<proto::VotingPayoff> {
    validate(value)?;
    Ok(proto::VotingPayoff {
        voters: value.voters.iter().map(|v| v.0).collect(),
        answers: value.answers.iter().map(|v| u32::from(*v)).collect(),
        index: value.index,
        stage: match value.stage {
            VotingPayoffStage::Selection => 1,
            VotingPayoffStage::Discard => 2,
        },
    })
}
pub(super) fn decode(value: proto::VotingPayoff) -> Wired<SemanticVotingPayoff> {
    let result = SemanticVotingPayoff {
        voters: value
            .voters
            .into_iter()
            .map(vizier_core::PlayerId)
            .collect(),
        answers: value
            .answers
            .into_iter()
            .map(|v| u16::try_from(v).map_err(|_| invalid("graph.voting_payoff.answer")))
            .collect::<Wired<_>>()?,
        index: value.index,
        stage: match value.stage {
            1 => VotingPayoffStage::Selection,
            2 => VotingPayoffStage::Discard,
            _ => return Err(invalid("graph.voting_payoff.stage")),
        },
    };
    validate(&result)?;
    Ok(result)
}

pub(super) fn encode_progress(
    graph: &vizier_magic::SemanticReferenceGraph,
) -> Wired<Option<proto::VotingPayoff>> {
    graph.voting_payoff.as_ref().map(encode).transpose()
}
