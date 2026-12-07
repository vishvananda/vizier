use super::{StateValidationError, ZoneChangeError, fmt};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventApplyError {
    EmptyBatch,
    StaleEvent,
    InvalidVisibility,
    InvalidDraw,
    InvalidShuffle,
    InvalidReorder,
    InvalidRandomSelection,
    InvalidRandomOutcome,
    CursorOverflow,
    InvalidDamage,
    InvalidDamageSource,
    InvalidDamageScope,
    DamageOverflow,
    Precondition,
    UnknownGame,
    UnknownPlayer,
    UnknownTeam,
    UnknownFlow,
    UnknownObject,
    UnknownComponent,
    WrongObjectRole,
    Arena,
    IdentityMismatch,
    JournalCapacity,
    Zone(ZoneChangeError),
    State(StateValidationError),
}

impl fmt::Display for EventApplyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Zone(error) => write!(formatter, "zone change: {error}"),
            Self::State(error) => write!(formatter, "state validation: {error}"),
            other => formatter.write_str(match other {
                Self::StaleEvent => "event metadata is stale or empty",
                Self::EmptyBatch => "committed event batch is empty",
                Self::InvalidVisibility => "event visibility is invalid",
                Self::InvalidDraw => "card draw does not move cards from library to hand",
                Self::InvalidShuffle => "region shuffle or RNG transcript is invalid",
                Self::InvalidReorder => "region reorder is invalid",
                Self::InvalidRandomSelection => {
                    "random region selection or RNG transcript is invalid"
                }
                Self::InvalidRandomOutcome => "random outcome or RNG transcript is invalid",
                Self::CursorOverflow => "event cursor overflow",
                Self::InvalidDamage => "damage event is empty or has a nonpositive amount",
                Self::InvalidDamageSource => "damage event references an unknown source",
                Self::InvalidDamageScope => "damage source and recipient are in different games",
                Self::DamageOverflow => "damage arithmetic overflow",
                Self::Precondition => "event mutation precondition failed",
                Self::UnknownGame => "event references an unknown game",
                Self::UnknownPlayer => "event references an unknown player",
                Self::UnknownTeam => "event references an unknown team",
                Self::UnknownFlow => "event references an unknown flow",
                Self::UnknownObject => "event references an unknown object",
                Self::UnknownComponent => "event references an unknown card component",
                Self::WrongObjectRole => "event object has the wrong role",
                Self::Arena => "event arena operation failed",
                Self::IdentityMismatch => "event allocated an unexpected identity",
                Self::JournalCapacity => "event undo journal capacity exceeded",
                Self::Zone(_) | Self::State(_) => unreachable!(),
            }),
        }
    }
}

impl std::error::Error for EventApplyError {}
