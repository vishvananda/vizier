use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacteristicRuleError {
    DuplicateRegistration,
}

impl fmt::Display for CharacteristicRuleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("duplicate characteristic rule registration")
    }
}

impl std::error::Error for CharacteristicRuleError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacteristicError {
    UnknownObject,
    UnknownDefinition,
    UnknownFace,
    UnknownAbility,
    FaceDefinitionMismatch,
    UnknownFaceDownRule,
    TokenDefinitionUnavailable,
    NoCardCharacteristics,
    MissingChosenValue,
    MissingCharacteristicVariable,
    UnknownEffectOperation,
    UnknownEffectSelector,
    MissingEffectCapture,
    InvalidEffectCapture,
    InvalidEffectCaptureRange,
    NumericOverflow,
    ConditionCacheMismatch,
    ConditionProgram,
}

impl fmt::Display for CharacteristicError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::UnknownObject => "unknown object",
            Self::UnknownDefinition => "unknown card definition",
            Self::UnknownFace => "unknown face definition",
            Self::UnknownAbility => "unknown ability definition",
            Self::FaceDefinitionMismatch => "face does not belong to the card definition",
            Self::UnknownFaceDownRule => "face-down characteristic rule is not registered",
            Self::TokenDefinitionUnavailable => "token definition is unavailable",
            Self::NoCardCharacteristics => "object does not have card characteristics",
            Self::MissingChosenValue => "numeric expression requires a chosen value",
            Self::MissingCharacteristicVariable => "numeric expression requires a rules query",
            Self::UnknownEffectOperation => "continuous effect operation is not registered",
            Self::UnknownEffectSelector => "continuous effect selector is not registered",
            Self::MissingEffectCapture => "continuous effect capture is missing",
            Self::InvalidEffectCapture => "continuous effect capture has the wrong type",
            Self::InvalidEffectCaptureRange => "continuous effect capture range is out of bounds",
            Self::NumericOverflow => "characteristic arithmetic overflow",
            Self::ConditionProgram => "condition program could not be evaluated",
            Self::ConditionCacheMismatch => "query-local condition cache disagrees with reference",
        })
    }
}

impl std::error::Error for CharacteristicError {}
