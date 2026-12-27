//! Public ordered voting over selected objects or a finite named domain.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, CaptureKind, CaptureSpec,
    ProgramKind, ValueType,
};
use vizier_core::CanonicalHasher;

/// The greatest number that a secret number choice offers.
pub const MAXIMUM_CHOSEN_NUMBER: u8 = 62;
pub const VOTE_OBJECTS_CAPTURE: u16 = 65_528;
pub const VOTE_OPTIONS_CAPTURE: u16 = 65_529;
pub const VOTE_FIRST_VOTERS_CAPTURE: u16 = 65_526;
pub const VOTE_SECOND_VOTERS_CAPTURE: u16 = 65_527;
pub const VOTE_FIRST_COUNT_CAPTURE: u16 = 65_524;
pub const VOTE_SECOND_COUNT_CAPTURE: u16 = 65_525;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoteDomain {
    Objects,
    /// An object that each voter names without sight of the other answers.
    SecretObjects {
        /// A voter may name none.
        up_to_one: bool,
    },
    Colors(u8),
    Named(Vec<String>),
    /// Words that each voter names without sight of the other answers. All
    /// answers are shown with the last one.
    Secret {
        names: Vec<String>,
        /// Only the opponents of the controller vote.
        opponents_only: bool,
    },
    /// A number that each voter chooses without sight of the other answers.
    /// All answers are shown with the last one.
    Number {
        lowest: u8,
        highest: u8,
        voters: SecretVoters,
    },
    /// A player that each voter names without sight of the other answers.
    Players {
        /// A voter names another player.
        others_only: bool,
    },
    /// Objects that players choose without sight of the other choices. A
    /// choice is no vote: no rule gives a second one, and the choice of a
    /// player who left before the reveal is not made (rule 800.4a).
    Chosen {
        voters: SecretVoters,
        /// Each player chooses one of the candidates that they control and
        /// one of the others, each from those that are there.
        own_and_other: bool,
    },
}

/// Who chooses without sight of the other choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretVoters {
    Everyone,
    /// The opponents of the controller.
    Opponents,
    /// The controller and the one player that the ability targets.
    ControllerAndTarget,
}

impl VoteDomain {
    /// Whether each answer stays hidden until the last one.
    #[must_use]
    pub const fn is_secret(&self) -> bool {
        matches!(
            self,
            Self::Secret { .. }
                | Self::Number { .. }
                | Self::Players { .. }
                | Self::SecretObjects { .. }
                | Self::Chosen { .. }
        )
    }

    /// Whether each answer names one of the candidate objects.
    #[must_use]
    pub const fn over_objects(&self) -> bool {
        matches!(
            self,
            Self::Objects | Self::SecretObjects { .. } | Self::Chosen { .. }
        )
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Objects
            | Self::SecretObjects { .. }
            | Self::Players { .. }
            | Self::Chosen { .. } => true,
            // The options and the hidden answer are at most 64.
            Self::Number {
                lowest, highest, ..
            } => lowest < highest && *highest <= MAXIMUM_CHOSEN_NUMBER,
            Self::Colors(mask) => *mask != 0 && *mask & !31 == 0,
            Self::Named(names) | Self::Secret { names, .. } => {
                (2..=63).contains(&names.len())
                    && names.iter().enumerate().all(|(index, name)| {
                        !name.is_empty()
                            && name.len() <= 128
                            && name.trim() == name
                            && !name.chars().any(char::is_control)
                            && !names[..index].contains(name)
                    })
            }
        }
    }
}
impl vizier_core::CanonicalEncode for VoteDomain {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        match self {
            Self::Objects => hash.tag(1),
            Self::Colors(mask) => {
                hash.tag(2);
                hash.tag(*mask);
            }
            Self::Named(names) => {
                hash.tag(3);
                hash.u32(u32::try_from(names.len()).expect("bounded vote domain"));
                for name in names {
                    hash.bytes(name.as_bytes());
                }
            }
            Self::Secret {
                names,
                opponents_only,
            } => {
                hash.tag(4);
                hash.tag(u8::from(*opponents_only));
                hash.u32(u32::try_from(names.len()).expect("bounded vote domain"));
                for name in names {
                    hash.bytes(name.as_bytes());
                }
            }
            Self::Number {
                lowest,
                highest,
                voters,
            } => {
                hash.tag(5);
                hash.tag(*lowest);
                hash.tag(*highest);
                hash.tag(*voters as u8);
            }
            Self::Chosen {
                voters,
                own_and_other,
            } => {
                hash.tag(8);
                hash.tag(*voters as u8);
                hash.tag(u8::from(*own_and_other));
            }
            Self::Players { others_only } => {
                hash.tag(6);
                hash.tag(u8::from(*others_only));
            }
            Self::SecretObjects { up_to_one } => {
                hash.tag(7);
                hash.tag(u8::from(*up_to_one));
            }
        }
    }
}
pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Player,
            ValueType::ObjectSet,
            ValueType::VoteDomain,
        ],
        required_capabilities: &[Capability::CandidateSelection, Capability::PlayerDecision],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuationWithCaptures(&[
            CaptureSpec {
                tag: VOTE_FIRST_COUNT_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
            CaptureSpec {
                tag: VOTE_SECOND_COUNT_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
            CaptureSpec {
                tag: VOTE_FIRST_VOTERS_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::PlayerSet,
            },
            CaptureSpec {
                tag: VOTE_SECOND_VOTERS_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::PlayerSet,
            },
            CaptureSpec {
                tag: VOTE_OBJECTS_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::ObjectSet,
            },
            CaptureSpec {
                tag: VOTE_OPTIONS_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
            CaptureSpec {
                tag: crate::TALLIED_PLAYERS_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::PlayerSet,
            },
        ]),
        base_work: 1,
        per_item_work: 1,
    }
}
