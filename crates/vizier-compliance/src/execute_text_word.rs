use vizier_content_magic::BasicLandType;
use vizier_magic::state::{Color, TextWordSubstitution};

use super::{ActionStatus, ComplianceError, Driver, MagicEngine, PlayerId, proto};

impl Driver {
    pub(super) fn choose_text_word(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
    ) -> Result<ActionStatus, ComplianceError> {
        let pending = self
            .pending_text_word
            .take()
            .ok_or_else(|| ComplianceError::invalid("text-word choice has no pending decision"))?;
        if pending.authority != actor {
            self.pending_text_word = Some(pending);
            return Ok(ActionStatus::Rejected(
                "choice actor is not the decision authority".to_owned(),
            ));
        }
        if action.occurrence != 0 || self.object(engine, &action.source)? != pending.source {
            self.pending_text_word = Some(pending);
            return Ok(ActionStatus::Rejected(
                "choice source does not match the resolving spell".to_owned(),
            ));
        }
        let substitution = decode_substitution(action.value.as_ref())?;
        let Some(command) = pending.choose(substitution) else {
            self.pending_text_word = Some(pending);
            return Ok(ActionStatus::Rejected(
                "text-word choice must use distinct words from its requested domain".to_owned(),
            ));
        };
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("text-word choice lost its suspended command"))?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            command,
        )?;
        match outcome {
            vizier_magic::MagicOutcome::Committed(_) => Ok(ActionStatus::Committed),
            vizier_magic::MagicOutcome::Rejected(reason) => {
                self.pending_text_word = Some(pending);
                Ok(ActionStatus::Rejected(format!("{reason}")))
            }
            vizier_magic::MagicOutcome::Faulted(error) => {
                self.pending_text_word = Some(pending);
                Err(ComplianceError::fault(format!("engine fault: {error}")))
            }
            _ => {
                self.pending_text_word = Some(pending);
                Err(ComplianceError::invalid(
                    "text-word answer did not complete the mandatory choice",
                ))
            }
        }
    }
}

fn decode_substitution(
    value: Option<&proto::Value>,
) -> Result<TextWordSubstitution, ComplianceError> {
    let Some(proto::value::Kind::TextWordSubstitution(value)) =
        value.and_then(|value| value.kind.as_ref())
    else {
        return Err(ComplianceError::invalid(
            "text-word choice requires basic_land_words or color_words",
        ));
    };
    match value.kind.as_ref() {
        Some(proto::text_word_substitution_value::Kind::BasicLandType(value)) => {
            Ok(TextWordSubstitution::BasicLandType {
                from: decode_basic_land_type(value.from)?,
                to: decode_basic_land_type(value.to)?,
            })
        }
        Some(proto::text_word_substitution_value::Kind::Color(value)) => {
            Ok(TextWordSubstitution::Color {
                from: decode_color(value.from)?,
                to: decode_color(value.to)?,
            })
        }
        None => Err(ComplianceError::invalid(
            "text-word substitution is missing its typed domain",
        )),
    }
}

fn decode_basic_land_type(value: i32) -> Result<BasicLandType, ComplianceError> {
    match proto::BasicLandType::try_from(value).ok() {
        Some(proto::BasicLandType::Plains) => Ok(BasicLandType::Plains),
        Some(proto::BasicLandType::Island) => Ok(BasicLandType::Island),
        Some(proto::BasicLandType::Swamp) => Ok(BasicLandType::Swamp),
        Some(proto::BasicLandType::Mountain) => Ok(BasicLandType::Mountain),
        Some(proto::BasicLandType::Forest) => Ok(BasicLandType::Forest),
        Some(proto::BasicLandType::Unspecified) | None => Err(ComplianceError::invalid(
            "text-word choice contains an invalid basic land type",
        )),
    }
}

fn decode_color(value: i32) -> Result<Color, ComplianceError> {
    match proto::Color::try_from(value).ok() {
        Some(proto::Color::White) => Ok(Color::White),
        Some(proto::Color::Blue) => Ok(Color::Blue),
        Some(proto::Color::Black) => Ok(Color::Black),
        Some(proto::Color::Red) => Ok(Color::Red),
        Some(proto::Color::Green) => Ok(Color::Green),
        Some(proto::Color::Unspecified) | None => Err(ComplianceError::invalid(
            "text-word choice contains an invalid color",
        )),
    }
}
