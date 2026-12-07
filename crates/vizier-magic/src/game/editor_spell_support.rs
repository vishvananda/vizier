//! The constructor and its read-only discovery share one support boundary.
use super::{EditorSpell, PositionEditError};
use crate::{DefinitionId, MagicEngine};
use vizier_content_magic::AbilityDefinition;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorSpellUnavailable {
    PriorityWindow,
    Land,
    AlternateLayout,
    AlternateFace,
    AbsentManaCost,
    AdditionalCost,
    TargetCountCost,
    RestrictedVariable,
}
impl EditorSpellUnavailable {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::PriorityWindow => "priority_window",
            Self::Land => "land",
            Self::AlternateLayout => "alternate_layout",
            Self::AlternateFace => "alternate_face",
            Self::AbsentManaCost => "absent_mana_cost",
            Self::AdditionalCost => "additional_cost",
            Self::TargetCountCost => "target_count_cost",
            Self::RestrictedVariable => "restricted_variable",
        }
    }
}

pub(super) fn validate(engine: &MagicEngine, value: &EditorSpell) -> Result<(), PositionEditError> {
    if engine.player(value.owner).is_none() || engine.player(value.controller).is_none() {
        return Err(PositionEditError::MissingPlayer);
    }
    if value.modes.len() > 64
        || value.targets.len() > 64
        || value.paid_mana.len() > 256
        || value
            .targets
            .iter()
            .any(|group| group.targets.len() > 256 || group.divisions.len() > 256)
    {
        return Err(PositionEditError::Bounds);
    }
    super::super::zone_location(engine, value.origin)?;
    Ok(())
}

pub(super) fn ability(
    engine: &MagicEngine,
    definition: DefinitionId,
) -> Result<Option<&AbilityDefinition>, PositionEditError> {
    let card = engine
        .pack
        .catalog()
        .card(definition)
        .ok_or(PositionEditError::MissingDefinition)?;
    Ok(engine
        .pack
        .spell_ability_definition_for_face(card.default_face))
}

pub(super) fn unavailable(
    engine: &MagicEngine,
    definition: DefinitionId,
) -> Result<Option<EditorSpellUnavailable>, PositionEditError> {
    let card = engine
        .pack
        .catalog()
        .card(definition)
        .ok_or(PositionEditError::MissingDefinition)?;
    let face = engine
        .pack
        .catalog()
        .face(card.default_face)
        .ok_or(PositionEditError::MissingDefinition)?;
    let reason = if engine.pack.is_land(definition) {
        Some(EditorSpellUnavailable::Land)
    } else if card.layout != vizier_content_magic::Layout::Normal {
        Some(EditorSpellUnavailable::AlternateLayout)
    } else if face.bestow_cost.is_some() || face.mutate.is_some() {
        Some(EditorSpellUnavailable::AlternateFace)
    } else if engine
        .pack
        .catalog()
        .cost(face.mana_cost)
        .is_none_or(|cost| cost.symbols.is_empty())
    {
        Some(EditorSpellUnavailable::AbsentManaCost)
    } else if let Some(ability) = ability(engine, definition)? {
        if !ability.additional_costs.is_empty() {
            Some(EditorSpellUnavailable::AdditionalCost)
        } else if ability.target_count_cost_increase.is_some() {
            Some(EditorSpellUnavailable::TargetCountCost)
        } else if ability.variable_mana_requirement.is_some() || ability.variable_maximum.is_some()
        {
            Some(EditorSpellUnavailable::RestrictedVariable)
        } else {
            None
        }
    } else {
        None
    };
    Ok(reason)
}
