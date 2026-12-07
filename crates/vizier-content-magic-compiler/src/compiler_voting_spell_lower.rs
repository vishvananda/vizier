//! Lower authored ballot payoffs through the canonical runtime program owner.
use crate::compiler_voting::VotingOutcome;
use crate::{AbilitySpec, EffectPrimitive, EffectSpec};
use vizier_content_magic::voting_payoff_program::{PayoffKind, PayoffProgram, build};

pub(super) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    let [EffectSpec::Primitive(EffectPrimitive::ConductVote(vote))] = spec.effects.as_slice()
    else {
        return None;
    };
    let (selection, kind) = match &vote.outcome {
        VotingOutcome::OpponentResources { selection } => {
            (selection, PayoffKind::OpponentResources)
        }
        VotingOutcome::VoterTurnsControl {
            selection,
            exile_source,
        } => (
            selection,
            PayoffKind::VoterTurnsControl {
                exile_source: *exile_source,
            },
        ),
        VotingOutcome::Move(_)
        | VotingOutcome::Protection
        | VotingOutcome::Branches { .. }
        | VotingOutcome::PerVote { .. } => return None,
    };
    Some(build(&PayoffProgram {
        domain: vote.domain.clone(),
        card_types: selection
            .types
            .iter()
            .fold(0, |mask, kind| mask | (1 << (*kind as u8))),
        kind,
    }))
}
