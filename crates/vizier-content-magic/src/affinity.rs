//! Typed cost reduction printed as “affinity for …”.

use vizier_rules::{Operation, Program, ProgramKind, RestrictionKind};

use crate::PermanentType;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AffinityQuality {
    PermanentType(PermanentType),
    Subtype(String),
    Tokens,
}

impl AffinityQuality {
    #[must_use]
    pub fn printed_plural(&self) -> String {
        match self {
            Self::PermanentType(kind) => format!("{}s", kind.oracle_name().to_ascii_lowercase()),
            Self::Subtype(name) if matches!(name.as_str(), "Equipment" | "Plains") => name.clone(),
            Self::Subtype(name) => crate::rules_text::subtype_plural::plural(name),
            Self::Tokens => "tokens".to_owned(),
        }
    }

    #[must_use]
    pub fn printed_singular(&self) -> String {
        match self {
            Self::PermanentType(kind) => kind.oracle_name().to_ascii_lowercase(),
            Self::Subtype(name) => name.clone(),
            Self::Tokens => "token".to_owned(),
        }
    }
}

/// Recognizes the exact fixed-arity affinity restriction on a static ability.
#[must_use]
pub fn decode_affinity(program: &Program) -> Option<AffinityQuality> {
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
    {
        return None;
    }
    match program.operations.as_slice() {
        [
            Operation::ConstInt { out, value },
            Operation::EmitRestriction {
                kind: RestrictionKind::AffinityForPermanentType,
                inputs,
            },
            Operation::Return,
        ] if inputs.as_slice() == [*out] => PermanentType::ALL
            .into_iter()
            .find(|kind| i64::from(kind.runtime_bit()) == *value)
            .map(AffinityQuality::PermanentType),
        [
            Operation::ConstSubtype { out, value },
            Operation::EmitRestriction {
                kind: RestrictionKind::AffinityForSubtype,
                inputs,
            },
            Operation::Return,
        ] if inputs.as_slice() == [*out] && !value.is_empty() => {
            Some(AffinityQuality::Subtype(value.clone()))
        }
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::AffinityForTokens,
                inputs,
            },
            Operation::Return,
        ] if inputs.is_empty() => Some(AffinityQuality::Tokens),
        _ => None,
    }
}
