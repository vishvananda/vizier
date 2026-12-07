//! Evaluate a static guard only in the layer where its contribution applies.
use super::{CharacteristicError, CharacteristicQuery, MatchingStaticContribution, Phase};
use vizier_content_magic::StaticOperation;

pub(super) fn holds(
    query: &mut CharacteristicQuery<'_>,
    phase: Phase,
    contribution: &MatchingStaticContribution<'_>,
) -> Result<bool, CharacteristicError> {
    let guarded_phase = phase == Phase::Modifier
        || phase == Phase::Ability
            && matches!(
                contribution.operation,
                StaticOperation::GrantSelectedKeyword(_)
                    | StaticOperation::GrantAbility { .. }
                    | StaticOperation::ModifyPowerToughness {
                        keyword: Some(_),
                        ..
                    }
                    | StaticOperation::RemoveAllAbilities { .. }
            )
        || phase == Phase::Animation
            && matches!(
                contribution.operation,
                StaticOperation::AnimateBasicLand { .. }
            );
    Ok(!guarded_phase || contribution.condition_holds(query)?)
}
