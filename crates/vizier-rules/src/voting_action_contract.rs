//! Public ordered voting over selected objects or a finite named domain.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, CaptureKind, CaptureSpec,
    ProgramKind, ValueType,
};
use vizier_core::CanonicalHasher;

pub const VOTE_OBJECTS_CAPTURE: u16 = 65_528;
pub const VOTE_OPTIONS_CAPTURE: u16 = 65_529;
pub const VOTE_FIRST_VOTERS_CAPTURE: u16 = 65_526;
pub const VOTE_SECOND_VOTERS_CAPTURE: u16 = 65_527;
pub const VOTE_FIRST_COUNT_CAPTURE: u16 = 65_524;
pub const VOTE_SECOND_COUNT_CAPTURE: u16 = 65_525;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoteDomain {
    Objects,
    Colors(u8),
    Named(Vec<String>),
    /// Words that each voter names without sight of the other answers. All
    /// answers are shown with the last one.
    Secret {
        names: Vec<String>,
        /// Only the opponents of the controller vote.
        opponents_only: bool,
    },
}
impl VoteDomain {
    #[must_use]
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Objects => true,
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
        ]),
        base_work: 1,
        per_item_work: 1,
    }
}
