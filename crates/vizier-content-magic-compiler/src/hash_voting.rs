//! Canonical encoding of voting operands in the effect hash domain.
use crate::compiler_voting::{VotingOutcome, VotingSpec};
pub(crate) fn hash_spec(hash: &mut vizier_core::CanonicalHasher, vote: &VotingSpec) {
    hash.bytes(b"effect.conduct-vote-v1");
    hash.value(&vote.domain);
    if let Some(selection) = &vote.selection {
        hash.tag(1);
        vizier_content_magic::program_hash::hash_region_kind(hash, selection.region);
        hash.u64(selection.types.len() as u64);
        for kind in &selection.types {
            hash.tag(*kind as u8);
        }
        hash.u64(selection.excluded.len() as u64);
        for kind in &selection.excluded {
            hash.tag(*kind as u8);
        }
        hash.bool(selection.not_controller);
    } else {
        hash.tag(0);
    }
    match &vote.outcome {
        VotingOutcome::OpponentResources { selection } => {
            hash.tag(5);
            hash.u64(selection.types.len() as u64);
            for kind in &selection.types {
                hash.tag(*kind as u8);
            }
        }
        VotingOutcome::VoterTurnsControl {
            selection,
            exile_source,
        } => {
            hash.tag(6);
            hash.bool(*exile_source);
            hash.u64(selection.types.len() as u64);
            for kind in &selection.types {
                hash.tag(*kind as u8);
            }
        }
        VotingOutcome::Move(region) => {
            hash.tag(1);
            vizier_content_magic::program_hash::hash_region_kind(hash, *region);
        }
        VotingOutcome::Protection => hash.tag(2),
        VotingOutcome::Branches { first, second } => {
            hash.tag(3);
            for branch in [first, second] {
                hash.u64(branch.len() as u64);
                for effect in branch {
                    crate::hash::hash_effect_spec(hash, effect);
                }
            }
        }
        VotingOutcome::PerVote { first, second } => {
            hash.tag(4);
            for effects in [first, second] {
                hash.u64(effects.len() as u64);
                for effect in effects {
                    crate::hash::hash_effect_spec(hash, effect);
                }
            }
        }
    }
}
