//! Operand metadata for the production characteristic operation vocabulary.
//! This describes consumed fields; it does not authorize their disclosure.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{CharacteristicEffectOperation, CharacteristicError, TypedValue};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacteristicCaptureKind {
    Object,
    Integer,
    Player,
    Color,
    Keyword,
    Ability,
    BasicLandType,
    LandType,
    CardName,
}

impl CharacteristicCaptureKind {
    fn matches<O, C>(self, value: &TypedValue<O, C>) -> bool {
        if let (Self::LandType, TypedValue::Integer(tag)) = (self, value) {
            return vizier_content_magic::LandType::from_runtime_tag(tag.get()).is_some();
        }
        matches!(
            (self, value),
            (Self::Object, TypedValue::Object(_))
                | (Self::Integer, TypedValue::Integer(_))
                | (Self::Player, TypedValue::Player(_))
                | (Self::Color, TypedValue::Color(_))
                | (Self::Keyword, TypedValue::KeywordAbility(_))
                | (Self::Ability, TypedValue::AbilityDefinition(_))
                | (Self::BasicLandType, TypedValue::BasicLandType(_))
                | (Self::CardName, TypedValue::CardName(_))
        )
    }
}

impl CharacteristicEffectOperation {
    /// Visit each operand in reader order. Repeated slots remain repeated;
    /// optional operands are visited only when the registered reader uses them.
    ///
    /// # Errors
    /// Propagates the callback's error without visiting remaining operands.
    pub fn visit_captures<X>(
        &self,
        mut visit: impl FnMut(usize, CharacteristicCaptureKind) -> Result<(), X>,
    ) -> Result<(), X> {
        use CharacteristicCaptureKind as K;
        match *self {
            Self::SetCardName {
                target_capture,
                name_capture,
            } => {
                visit(target_capture, K::Object)?;
                visit(name_capture, K::CardName)?;
            }
            Self::RemoveAbility { ability_capture } => visit(ability_capture, K::Ability)?,
            Self::AddPowerToughness {
                target_capture,
                power_capture,
                toughness_capture,
            } => {
                visit(target_capture, K::Object)?;
                visit(power_capture, K::Integer)?;
                visit(toughness_capture, K::Integer)?;
            }
            Self::ChangeCapturedCardTypes {
                target_capture,
                card_types_capture,
                type_change_capture,
                subtype_capture,
            } => {
                visit(target_capture, K::Object)?;
                visit(card_types_capture, K::Integer)?;
                visit(type_change_capture, K::Integer)?;
                visit(subtype_capture, K::Integer)?;
            }
            Self::SetPowerToughness {
                target_capture,
                power_capture,
                toughness_capture,
            } => {
                visit(target_capture, K::Object)?;
                if let Some(index) = power_capture {
                    visit(index, K::Integer)?;
                }
                if let Some(index) = toughness_capture {
                    visit(index, K::Integer)?;
                }
            }
            Self::SetController {
                target_capture,
                controller_capture,
            } => {
                visit(target_capture, K::Object)?;
                visit(controller_capture, K::Player)?;
            }
            Self::SetColors {
                target_capture,
                color_captures,
            }
            | Self::AddColors {
                target_capture,
                color_captures,
            } => {
                visit(target_capture, K::Object)?;
                for index in color_captures {
                    visit(index, K::Color)?;
                }
            }
            Self::SetColor {
                target_capture,
                color_capture,
            } => {
                visit(target_capture, K::Object)?;
                visit(color_capture, K::Color)?;
            }
            Self::GrantKeyword {
                target_capture,
                keyword_capture,
            } => {
                visit(target_capture, K::Object)?;
                visit(keyword_capture, K::Keyword)?;
            }
            Self::GrantSupertype {
                target_capture,
                supertype_capture,
            }
            | Self::RemoveSupertype {
                target_capture,
                supertype_capture,
            } => {
                visit(target_capture, K::Object)?;
                visit(supertype_capture, K::Integer)?;
            }
            Self::GrantLandTypeLandwalk {
                target_capture,
                land_type_capture,
                ..
            } => {
                visit(target_capture, K::Object)?;
                visit(land_type_capture, K::LandType)?;
            }
            Self::RemoveKeyword { keyword_capture } => visit(keyword_capture, K::Keyword)?,
            Self::GrantAbilityWithSpending {
                target_capture,
                ability_capture,
                color_capture,
            } => {
                visit(target_capture, K::Object)?;
                visit(ability_capture, K::Ability)?;
                visit(color_capture, K::Color)?;
            }
            Self::GrantAbility {
                target_capture,
                ability_capture,
            }
            | Self::GrantAbilityInstance {
                target_capture,
                ability_capture,
            } => {
                visit(target_capture, K::Object)?;
                visit(ability_capture, K::Ability)?;
            }
            Self::SetBasicLandType { target_capture, .. }
            | Self::SetColorless { target_capture }
            | Self::SwitchPowerToughness { target_capture } => visit(target_capture, K::Object)?,
            Self::SubstituteBasicLandType {
                target_capture,
                from_capture,
                to_capture,
            } => {
                visit(target_capture, K::Object)?;
                visit(from_capture, K::BasicLandType)?;
                visit(to_capture, K::BasicLandType)?;
            }
            Self::SubstituteColor {
                target_capture,
                from_capture,
                to_capture,
            } => {
                visit(target_capture, K::Object)?;
                visit(from_capture, K::Color)?;
                visit(to_capture, K::Color)?;
            }
            Self::BecomeAura
            | Self::BecomeNonAura
            | Self::CopyValues
            | Self::AddCardType { .. }
            | Self::RemoveAllAbilities
            | Self::SetPowerToughnessToManaValue => {}
        }
        Ok(())
    }

    /// A native part with no operands may retain references to its locked objects.
    /// This validates the producer's shape, not permission to disclose it.
    pub fn validate_part_capture_shape<O: PartialEq, C>(
        &self,
        affected: &crate::state::AffectedSetPolicy<O>,
        captures: &[TypedValue<O, C>],
    ) -> Result<(), CharacteristicError> {
        if self.validate_capture_shape(&captures[..0]).is_ok()
            && captures.iter().all(|value| {
                matches!((affected, value),
                (crate::state::AffectedSetPolicy::Locked(targets), TypedValue::Object(reference))
                    if targets.contains(reference))
            })
        {
            return Ok(());
        }
        self.validate_capture_shape(captures)
    }

    /// Validate a complete operand slice without accepting unused payload fields.
    /// Callers still validate content, object permission/legality and semantic
    /// values. This stricter construction check does not change live evaluation.
    ///
    /// # Errors
    /// Rejects missing operands, type conflicts, holes and unused extra captures.
    pub fn validate_capture_shape<O, C>(
        &self,
        captures: &[TypedValue<O, C>],
    ) -> Result<(), CharacteristicError> {
        let mut used = BTreeSet::new();
        self.visit_captures(|index, kind| {
            let value = captures
                .get(index)
                .ok_or(CharacteristicError::MissingEffectCapture)?;
            if !kind.matches(value) {
                return Err(CharacteristicError::InvalidEffectCapture);
            }
            used.insert(index);
            Ok(())
        })?;
        if used.len() != captures.len() {
            return Err(CharacteristicError::InvalidEffectCapture);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "effect_capture_shape_tests.rs"]
mod tests;
