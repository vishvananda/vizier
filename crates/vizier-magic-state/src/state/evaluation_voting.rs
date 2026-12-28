//! Retained public voting facts. The kernel owns ballot admission and tallying.
use super::{Color, ObjectReference};
use vizier_core::PlayerId;
use vizier_engine::voting::Voting;
use vizier_rules::{MAXIMUM_CHOSEN_NUMBER, VoteDomain};
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoteChoice {
    Object(ObjectReference),
    Color(Color),
    Option(u16),
    /// A ballot that its voter may leave empty, left empty.
    Abstain,
    /// A secret answer of another player, in a state rebuilt from a player's
    /// view. No tally counts it.
    Hidden,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VotingInstruction {
    pub controller: PlayerId,
    pub objects: Vec<ObjectReference>,
    /// Earlier votes on objects that are no longer eligible for new ballots.
    pub historical_objects: Vec<ObjectReference>,
    pub domain: VoteDomain,
    /// The ballots, by their place in the schedule, that a voter may leave
    /// empty, in order.
    pub optional_ballots: Vec<u32>,
    /// The targeted player who chooses beside the controller.
    pub partner: Option<PlayerId>,
    pub ballots: Option<Voting<PlayerId, VoteChoice>>,
}
impl VotingInstruction {
    #[must_use]
    pub fn alternatives(&self) -> Option<Vec<VoteChoice>> {
        let mut alternatives: Vec<VoteChoice> = match &self.domain {
            VoteDomain::Objects | VoteDomain::SecretObjects { .. } | VoteDomain::Chosen { .. } => {
                self.objects
                    .iter()
                    .chain(&self.historical_objects)
                    .cloned()
                    .map(VoteChoice::Object)
                    .collect()
            }
            VoteDomain::Colors(mask) => Color::ALL
                .into_iter()
                .enumerate()
                .filter_map(|(index, color)| {
                    (mask & (1 << index) != 0).then_some(VoteChoice::Color(color))
                })
                .collect(),
            VoteDomain::Named(names) | VoteDomain::Secret { names, .. } => (0..names.len())
                .map(|index| u16::try_from(index).ok().map(VoteChoice::Option))
                .collect::<Option<_>>()?,
            // A number is its own option.
            VoteDomain::Number {
                lowest, highest, ..
            } => (*lowest..=*highest)
                .map(|number| VoteChoice::Option(u16::from(number)))
                .collect(),
            // A player is named by their number. A decision offers those who
            // can be named when it is asked.
            VoteDomain::Players { .. } => (1..=u16::from(MAXIMUM_CHOSEN_NUMBER))
                .map(VoteChoice::Option)
                .collect(),
        };
        if self.domain.is_secret() {
            alternatives.push(VoteChoice::Hidden);
        }
        if !self.optional_ballots.is_empty() {
            alternatives.push(VoteChoice::Abstain);
        }
        Some(alternatives)
    }

    /// Whether the voter who is next may leave the ballot empty.
    #[must_use]
    pub fn next_ballot_is_optional(&self) -> bool {
        self.ballots.as_ref().is_some_and(|ballots| {
            let cast = ballots
                .ballots()
                .take_while(|(_, answer)| answer.is_some())
                .count();
            u32::try_from(cast).is_ok_and(|next| self.optional_ballots.binary_search(&next).is_ok())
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
            Self::Abstain => hash.tag(4),
            Self::Hidden => hash.tag(5),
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
        // Absent from a vote without such a ballot, so its hash is unchanged.
        if !self.optional_ballots.is_empty() {
            hash.u64(self.optional_ballots.len() as u64);
            for ballot in &self.optional_ballots {
                hash.u32(*ballot);
            }
        }
        if let Some(partner) = self.partner {
            hash.value(&partner);
        }
    }
}
