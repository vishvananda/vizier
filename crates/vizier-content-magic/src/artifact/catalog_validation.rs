use vizier_core::DenseId;

use crate::{ManaColor, NumberExpr, NumberVariable};

use super::ArtifactError;

pub(super) fn valid_mana_value_expression(value: &NumberExpr) -> bool {
    match value {
        NumberExpr::Constant(value) => *value >= 0,
        NumberExpr::Variable(
            NumberVariable::ChosenX | NumberVariable::Star | NumberVariable::TargetManaValue,
        ) => true,
        NumberExpr::Variable(NumberVariable::ControllerSpeed)
        | NumberExpr::Extension(
            crate::NumberQuery::ControlledCreaturesWithCounterCount(_)
            | crate::NumberQuery::ControllerNonhandSpellsCastThisTurn
            | crate::NumberQuery::ControlledPermanentColorCount
            | crate::NumberQuery::SelectedManaSymbols { .. }
            | crate::NumberQuery::ControlledBasicLandTypeCount
            | crate::NumberQuery::GraveyardCardTypeCount(_)
            | crate::NumberQuery::TimesKicked(_)
            | crate::NumberQuery::ControllerOpponentsAttackedThisCombat
            | crate::NumberQuery::ControllerAttackingCreatureCount
            | crate::NumberQuery::ControlledColoredCreaturesCount(_)
            | crate::NumberQuery::ControllerHandCardCount
            | crate::NumberQuery::ControllerCommanderColorCount
            | crate::NumberQuery::ControlledCreatureCount
            | crate::NumberQuery::AdditionalCostObjectPower
            | crate::NumberQuery::GrantingObjectCounterCount(_)
            | crate::NumberQuery::SourceCounterCount(_),
        ) => false,
        NumberExpr::Add(left, right) | NumberExpr::Subtract(left, right) => {
            valid_mana_value_expression(left) && valid_mana_value_expression(right)
        }
    }
}

pub(super) fn valid_positive_cost_expression(value: &NumberExpr) -> bool {
    match value {
        NumberExpr::Constant(value) => *value > 0,
        // A count that the game gives when the cost is determined (rule
        // 601.2f). It can be zero.
        NumberExpr::Variable(NumberVariable::ChosenX)
        | NumberExpr::Extension(
            crate::NumberQuery::SourceCounterCount(_)
            | crate::NumberQuery::ControllerHandCardCount
            | crate::NumberQuery::ControllerCommanderColorCount,
        ) => true,
        NumberExpr::Variable(
            NumberVariable::Star
            | NumberVariable::TargetManaValue
            | NumberVariable::ControllerSpeed,
        )
        | NumberExpr::Extension(
            crate::NumberQuery::ControlledCreaturesWithCounterCount(_)
            | crate::NumberQuery::ControllerNonhandSpellsCastThisTurn
            | crate::NumberQuery::ControlledPermanentColorCount
            | crate::NumberQuery::SelectedManaSymbols { .. }
            | crate::NumberQuery::ControlledBasicLandTypeCount
            | crate::NumberQuery::GraveyardCardTypeCount(_)
            | crate::NumberQuery::TimesKicked(_)
            | crate::NumberQuery::ControllerOpponentsAttackedThisCombat
            | crate::NumberQuery::ControllerAttackingCreatureCount
            | crate::NumberQuery::ControlledColoredCreaturesCount(_)
            | crate::NumberQuery::ControlledCreatureCount
            | crate::NumberQuery::AdditionalCostObjectPower
            | crate::NumberQuery::GrantingObjectCounterCount(_),
        ) => false,
        NumberExpr::Add(left, right) => {
            valid_positive_cost_expression(left) && valid_positive_cost_expression(right)
        }
        NumberExpr::Subtract(left, right) => {
            valid_mana_value_expression(left) && valid_mana_value_expression(right)
        }
    }
}

pub(super) fn valid_nonnegative_cost_expression(value: &NumberExpr) -> bool {
    match value {
        NumberExpr::Constant(value) => *value >= 0,
        NumberExpr::Variable(NumberVariable::ChosenX) => true,
        NumberExpr::Variable(
            NumberVariable::Star
            | NumberVariable::TargetManaValue
            | NumberVariable::ControllerSpeed,
        )
        | NumberExpr::Extension(
            crate::NumberQuery::ControlledCreaturesWithCounterCount(_)
            | crate::NumberQuery::ControllerNonhandSpellsCastThisTurn
            | crate::NumberQuery::ControlledPermanentColorCount
            | crate::NumberQuery::SelectedManaSymbols { .. }
            | crate::NumberQuery::ControlledBasicLandTypeCount
            | crate::NumberQuery::GraveyardCardTypeCount(_)
            | crate::NumberQuery::TimesKicked(_)
            | crate::NumberQuery::ControllerOpponentsAttackedThisCombat
            | crate::NumberQuery::ControllerAttackingCreatureCount
            | crate::NumberQuery::ControlledColoredCreaturesCount(_)
            | crate::NumberQuery::ControllerHandCardCount
            | crate::NumberQuery::ControllerCommanderColorCount
            | crate::NumberQuery::ControlledCreatureCount
            | crate::NumberQuery::AdditionalCostObjectPower
            | crate::NumberQuery::GrantingObjectCounterCount(_)
            | crate::NumberQuery::SourceCounterCount(_),
        )
        | NumberExpr::Subtract(_, _) => false,
        NumberExpr::Add(left, right) => {
            valid_nonnegative_cost_expression(left) && valid_nonnegative_cost_expression(right)
        }
    }
}

pub(super) fn validate_canonical_ids<K, D: ReferenceDomain + Copy>(
    ids: &[DenseId<K>],
    count: D,
    require_nonempty: bool,
) -> Result<(), ArtifactError> {
    if (require_nonempty && ids.is_empty())
        || ids
            .windows(2)
            .any(|pair| pair[0].index() >= pair[1].index())
    {
        return Err(ArtifactError::InvalidReference);
    }
    require_ids(ids, count)
}

pub(super) fn validate_canonical_colors(colors: &[ManaColor]) -> Result<(), ArtifactError> {
    if colors.is_empty()
        || colors.contains(&ManaColor::Colorless)
        || colors.windows(2).any(|pair| pair[0] >= pair[1])
    {
        return Err(ArtifactError::InvalidReference);
    }
    Ok(())
}

/// Validates a color list whose order carries meaning. Rules text renders these
/// lists in their stored order, so any order of distinct colors is admissible.
pub(super) fn validate_distinct_colors(colors: &[ManaColor]) -> Result<(), ArtifactError> {
    if colors.is_empty()
        || colors.contains(&ManaColor::Colorless)
        || colors
            .iter()
            .enumerate()
            .any(|(index, color)| colors[..index].contains(color))
    {
        return Err(ArtifactError::InvalidReference);
    }
    Ok(())
}

pub(super) fn check_id<K>(id: DenseId<K>, index: usize) -> Result<(), ArtifactError> {
    if usize::try_from(id.index()).ok() == Some(index) {
        Ok(())
    } else {
        Err(ArtifactError::InvalidReference)
    }
}

pub(in crate::artifact) trait ReferenceDomain {
    fn contains(self, index: usize) -> bool;
}
impl ReferenceDomain for usize {
    fn contains(self, index: usize) -> bool {
        index < self
    }
}
impl<T> ReferenceDomain for &crate::CatalogTable<T> {
    fn contains(self, index: usize) -> bool {
        self.get(index).is_some()
    }
}
impl ReferenceDomain for &crate::ProgramTable {
    fn contains(self, index: usize) -> bool {
        self.get(index).is_some()
    }
}

pub(super) fn require_id<K>(
    id: DenseId<K>,
    domain: impl ReferenceDomain,
) -> Result<(), ArtifactError> {
    if usize::try_from(id.index()).is_ok_and(|index| domain.contains(index)) {
        Ok(())
    } else {
        Err(ArtifactError::InvalidReference)
    }
}

pub(super) fn require_ids<K>(
    ids: &[DenseId<K>],
    length: impl ReferenceDomain + Copy,
) -> Result<(), ArtifactError> {
    for id in ids {
        require_id(*id, length)?;
    }
    Ok(())
}
