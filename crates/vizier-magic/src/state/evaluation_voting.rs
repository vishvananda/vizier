//! Retained public voting facts. The kernel owns ballot admission and tallying.
use super::{Color, ObjectReference};
use vizier_core::PlayerId;
use vizier_engine::voting::Voting;
use vizier_rules::VoteDomain;
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoteChoice {
    Object(ObjectReference),
    Color(Color),
    Option(u16),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VotingInstruction {
    pub controller: PlayerId,
    pub objects: Vec<ObjectReference>,
    /// Earlier votes on objects that are no longer eligible for new ballots.
    pub historical_objects: Vec<ObjectReference>,
    pub domain: VoteDomain,
    pub ballots: Option<Voting<PlayerId, VoteChoice>>,
}
impl VotingInstruction {
    #[must_use]
    pub fn alternatives(&self) -> Option<Vec<VoteChoice>> {
        Some(match &self.domain {
            VoteDomain::Objects => self
                .objects
                .iter()
                .chain(&self.historical_objects)
                .cloned()
                .map(VoteChoice::Object)
                .collect(),
            VoteDomain::Colors(mask) => Color::ALL
                .into_iter()
                .enumerate()
                .filter_map(|(index, color)| {
                    (mask & (1 << index) != 0).then_some(VoteChoice::Color(color))
                })
                .collect(),
            VoteDomain::Named(names) => (0..names.len())
                .map(|index| u16::try_from(index).ok().map(VoteChoice::Option))
                .collect::<Option<_>>()?,
        })
    }
}
impl vizier_core::CanonicalEncode for VoteChoice {
    fn encode_canonical(&self, hash: &mut vizier_core::CanonicalHasher) {
        match self {
            Self::Object(object) => {
                hash.tag(1);
                hash.value(object);
            }
            Self::Color(color) => {
                hash.tag(2);
                hash.tag(*color as u8);
            }
            Self::Option(index) => {
                hash.tag(3);
                hash.u32(u32::from(*index));
            }
        }
    }
}
impl vizier_core::CanonicalEncode for VotingInstruction {
    fn encode_canonical(&self, hash: &mut vizier_core::CanonicalHasher) {
        hash.value(&self.controller);
        hash.value(&self.domain);
        hash.u64(self.objects.len() as u64);
        for object in &self.objects {
            hash.value(object);
        }
        hash.u64(self.historical_objects.len() as u64);
        for object in &self.historical_objects {
            hash.value(object);
        }
        if let Some(ballots) = &self.ballots {
            hash.tag(1);
            hash.u64(ballots.ballots().count() as u64);
            for (voter, answer) in ballots.ballots() {
                hash.value(voter);
                if let Some(answer) = answer {
                    hash.tag(1);
                    hash.value(answer);
                } else {
                    hash.tag(0);
                }
            }
        } else {
            hash.tag(0);
        }
    }
}
