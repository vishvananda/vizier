//! Frozen domains and choices for one simultaneous sacrifice resolution step.
use vizier_content_magic::simultaneous_sacrifice::SacrificePair;
use vizier_core::{CanonicalEncode, CanonicalHasher, ObjectId, PlayerId};

use super::{LastKnownId, ObjectReference};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimultaneousSacrificeInstruction {
    pub player: PlayerId,
    pub pair: SacrificePair,
    pub maximum: u16,
    pub preparation: Option<SacrificePreparation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SacrificePreparation {
    pub players: Vec<SacrificeDomains>,
    /// One settled answer per slot in the APNAP prefix, including forced and
    /// empty slots. A player owes one slot for each domain or counted permanent.
    pub completed: Vec<SacrificeAnswer>,
}

/// A settled choice or public evidence that the role was already empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SacrificeAnswer {
    pub selected: Option<ObjectReference>,
    pub newly_eligible: Vec<LastKnownId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SacrificeDomains {
    pub player: PlayerId,
    pub candidates: [Vec<ObjectId>; 2],
}

impl CanonicalEncode for SimultaneousSacrificeInstruction {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.value(&self.player);
        hash.i64(self.pair.scope_operand());
        for domain in self.pair.domains {
            hash.i64(domain.tag());
        }
        hash.u32(u32::from(self.maximum));
        let Some(prepared) = &self.preparation else {
            hash.tag(0);
            return;
        };
        hash.tag(1);
        super::hash::hash_len(hash, prepared.players.len());
        for participant in &prepared.players {
            hash.value(&participant.player);
            for domain in &participant.candidates {
                super::hash::hash_len(hash, domain.len());
                for candidate in domain {
                    hash.value(candidate);
                }
            }
        }
        super::hash::hash_len(hash, prepared.completed.len());
        for answer in &prepared.completed {
            if let Some(reference) = &answer.selected {
                hash.tag(1);
                hash.value(reference);
            } else {
                hash.tag(0);
            }
            super::hash::hash_len(hash, answer.newly_eligible.len());
            for snapshot in &answer.newly_eligible {
                hash.value(snapshot);
            }
        }
    }
}
