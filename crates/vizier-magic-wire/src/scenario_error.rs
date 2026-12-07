use std::fmt;

use vizier_core::{ClientCommandId, PlayerId};
use vizier_magic::{ReplayError, SetupError};
use vizier_protocol::{FrameError, TextMessageError};

use crate::{WireError, state::ZoneKind};

/// A typed failure raised while loading or exercising an MTG scenario.
#[derive(Debug)]
pub enum ScenarioError {
    Text(TextMessageError),
    Setup(SetupError),
    Replay(ReplayError),
    Wire(WireError),
    Frame(FrameError),
    MissingField(&'static str),
    UnsupportedRuleset(String),
    InvalidInput {
        field: &'static str,
        reason: &'static str,
    },
    UnknownOracle(String),
    UnknownCommand(ClientCommandId),
    MissingObject {
        oracle: String,
        zone: ZoneKind,
        player: PlayerId,
    },
    MissingPlayer(PlayerId),
    MissingDefinition(u32),
    Mismatch {
        field: &'static str,
        expected: String,
        actual: String,
    },
    UnexpectedShape(&'static str),
    NumericOverflow(&'static str),
}

impl ScenarioError {
    pub(super) const fn missing(field: &'static str) -> Self {
        Self::MissingField(field)
    }

    pub(super) fn mismatch(
        field: &'static str,
        expected: impl fmt::Display,
        actual: impl fmt::Display,
    ) -> Self {
        Self::Mismatch {
            field,
            expected: expected.to_string(),
            actual: actual.to_string(),
        }
    }
}

impl fmt::Display for ScenarioError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(error) => write!(formatter, "scenario text: {error}"),
            Self::Setup(error) => write!(formatter, "scenario setup: {error}"),
            Self::Replay(error) => write!(formatter, "scenario replay: {error}"),
            Self::Wire(error) => write!(formatter, "scenario wire conversion: {error}"),
            Self::Frame(error) => write!(formatter, "scenario protocol frame: {error}"),
            Self::MissingField(field) => write!(formatter, "{field} is required"),
            Self::UnsupportedRuleset(ruleset) => {
                write!(formatter, "unsupported MTG ruleset {ruleset:?}")
            }
            Self::InvalidInput { field, reason } => write!(formatter, "invalid {field}: {reason}"),
            Self::UnknownOracle(oracle) => write!(formatter, "unknown Oracle ID {oracle}"),
            Self::UnknownCommand(command) => {
                write!(formatter, "cannot resend unknown command {}", command.0)
            }
            Self::MissingObject {
                oracle,
                zone,
                player,
            } => write!(formatter, "no {oracle} in {zone:?} for player {}", player.0),
            Self::MissingPlayer(player) => write!(formatter, "missing player {}", player.0),
            Self::MissingDefinition(definition) => {
                write!(
                    formatter,
                    "projection contains unknown definition {definition}"
                )
            }
            Self::Mismatch {
                field,
                expected,
                actual,
            } => write!(
                formatter,
                "{field} differed: expected {expected}, got {actual}"
            ),
            Self::UnexpectedShape(shape) => write!(formatter, "unexpected protocol shape: {shape}"),
            Self::NumericOverflow(field) => write!(formatter, "{field} overflow"),
        }
    }
}

impl std::error::Error for ScenarioError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Text(error) => Some(error),
            Self::Setup(error) => Some(error),
            Self::Replay(error) => Some(error),
            Self::Wire(error) => Some(error),
            Self::Frame(error) => Some(error),
            _ => None,
        }
    }
}

impl From<TextMessageError> for ScenarioError {
    fn from(error: TextMessageError) -> Self {
        Self::Text(error)
    }
}

impl From<SetupError> for ScenarioError {
    fn from(error: SetupError) -> Self {
        Self::Setup(error)
    }
}

impl From<ReplayError> for ScenarioError {
    fn from(error: ReplayError) -> Self {
        Self::Replay(error)
    }
}

impl From<WireError> for ScenarioError {
    fn from(error: WireError) -> Self {
        Self::Wire(error)
    }
}

impl From<FrameError> for ScenarioError {
    fn from(error: FrameError) -> Self {
        Self::Frame(error)
    }
}
