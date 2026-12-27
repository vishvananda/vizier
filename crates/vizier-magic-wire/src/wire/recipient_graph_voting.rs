//! Public vote histories contain no host identities or evaluator registers.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{Wired, decode_reference, encode_reference, ids, invalid, nonzero, proto};
use std::collections::BTreeSet;
use vizier_core::PlayerId;
use vizier_magic::{
    AnalysisHandle, SemanticAbilityHandle, SemanticPendingVoting, SemanticSnapshotHandle,
    SemanticVoteAnswer, SemanticVotingSubject,
};

/// Whether the ballots of each voter stand together: a voter with an
/// additional vote casts them one after the other (rule 701.38).
pub(super) fn consecutive(voters: &[PlayerId]) -> bool {
    let mut seen = BTreeSet::new();
    let mut previous = None;
    voters.iter().all(|voter| {
        let new = previous.replace(voter) != Some(voter);
        !new || seen.insert(*voter)
    })
}

fn check(value: &SemanticPendingVoting) -> Wired<()> {
    if value.voters.is_empty()
        || value.voters.len() > usize::from(u16::MAX)
        || value.voters.len() != value.answers.len()
        || value.historical_objects.len() > value.voters.len()
        || (!value.values.is_empty() && !value.historical_objects.is_empty())
        || !consecutive(&value.voters)
        || value
            .answers
            .iter()
            .position(Option::is_none)
            .is_none_or(|index| {
                value.voters[index] != value.decision_player
                    || value.answers[index..].iter().any(Option::is_some)
            })
    {
        return Err(invalid("graph.pending_voting"));
    }
    Ok(())
}
pub(super) fn encode(value: &SemanticPendingVoting) -> Wired<proto::PendingVoting> {
    check(value)?;
    let (subject, subject_kind) = match value.subject {
        SemanticVotingSubject::Spell(handle) => (handle.0, 2),
        SemanticVotingSubject::Ability(handle) => (handle.0, 3),
        SemanticVotingSubject::RetainedAbility(handle) => (handle.0, 9),
        SemanticVotingSubject::RetainedSpell(handle) => (handle.0, 11),
    };
    Ok(proto::PendingVoting {
        subject: nonzero(subject, "graph.pending_voting.subject")?,
        subject_kind,
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        voters: value.voters.iter().map(|p| p.0).collect(),
        objects: value.objects.iter().map(|object| object.0).collect(),
        historical_objects: value
            .historical_objects
            .iter()
            .map(|object| ids::reference(object).map(|reference| encode_reference(&reference)))
            .collect::<Wired<_>>()?,
        values: value
            .values
            .iter()
            .copied()
            .map(super::super::decision_value::encode)
            .collect(),
        answers: value
            .answers
            .iter()
            .map(|answer| proto::VotingAnswer {
                alternative: match answer {
                    Some(SemanticVoteAnswer::Alternative(index)) => Some(u32::from(*index)),
                    Some(SemanticVoteAnswer::Hidden) | None => None,
                },
                hidden: *answer == Some(SemanticVoteAnswer::Hidden),
            })
            .collect(),
    })
}
pub(super) fn decode(value: proto::PendingVoting) -> Wired<SemanticPendingVoting> {
    let subject = nonzero(value.subject, "graph.pending_voting.subject")?;
    let result = SemanticPendingVoting {
        subject: match value.subject_kind {
            2 => SemanticVotingSubject::Spell(AnalysisHandle(subject)),
            3 => SemanticVotingSubject::Ability(AnalysisHandle(subject)),
            9 => SemanticVotingSubject::RetainedAbility(SemanticAbilityHandle(subject)),
            11 => SemanticVotingSubject::RetainedSpell(SemanticSnapshotHandle(subject)),
            _ => return Err(invalid("graph.pending_voting.subject_kind")),
        },
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        voters: value.voters.into_iter().map(PlayerId).collect(),
        objects: value
            .objects
            .into_iter()
            .map(|object| {
                super::nonzero(object, "graph.pending_voting.object")
                    .map(vizier_magic::AnalysisHandle)
            })
            .collect::<Wired<_>>()?,
        historical_objects: value
            .historical_objects
            .into_iter()
            .map(|reference| ids::semantic_reference(&decode_reference(reference)?))
            .collect::<Wired<_>>()?,
        values: value
            .values
            .into_iter()
            .map(super::super::decision_value::decode)
            .collect::<Wired<_>>()?,
        answers: value
            .answers
            .into_iter()
            .map(|answer| match (answer.alternative, answer.hidden) {
                (Some(index), false) => u16::try_from(index)
                    .map(|index| Some(SemanticVoteAnswer::Alternative(index)))
                    .map_err(|_| invalid("graph.pending_voting.answer")),
                (None, hidden) => Ok(hidden.then_some(SemanticVoteAnswer::Hidden)),
                (Some(_), true) => Err(invalid("graph.pending_voting.answer")),
            })
            .collect::<Wired<_>>()?,
    };
    check(&result)?;
    Ok(result)
}
