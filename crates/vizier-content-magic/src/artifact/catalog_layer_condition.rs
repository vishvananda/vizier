//! The guards of changes to characteristics and of rules (rule 613.1).

use crate::{DefinitionCatalog, PermanentSetCondition, PermanentSetQuantifier, StaticOperation};

pub(super) fn permits(
    catalog: &DefinitionCatalog,
    condition: &PermanentSetCondition,
    operation: &StaticOperation,
) -> bool {
    // The engine asks the guard of a protection wherever it reads the
    // protection (rules 611.3a and 702.16a).
    if matches!(
        operation,
        StaticOperation::ProtectionFromColor { .. }
            | StaticOperation::ProtectionFromChosenColor { .. }
            | StaticOperation::ProtectionFromMulticolored { .. }
            | StaticOperation::ProtectionFromObjects { .. }
            | StaticOperation::ProtectionFromSharedColors { .. }
            | StaticOperation::ProtectionKeepsAttachments(..)
    ) {
        return true;
    }
    // Layers 6 and 7 ask the guard of each change that they apply.
    if matches!(
        operation,
        StaticOperation::RemoveAllAbilities { .. }
            | StaticOperation::RemoveSelectedKeyword(_)
            | StaticOperation::GrantActivatedAbilitiesFromAllGraveyards
            | StaticOperation::GrantActivatedAbilitiesFromLandCardsInGraveyards
            | StaticOperation::GrantActivatedAbilitiesFromLinkedExile
            | StaticOperation::GrantActivatedAbilitiesFromCraftedExile
            | StaticOperation::GrantActivatedAbilitiesFromSet { .. }
            | StaticOperation::GrantKeywordsFromSet { .. }
            | StaticOperation::ModifyPowerToughnessByCount { .. }
            | StaticOperation::ModifyPowerToughnessBySourceCounters { .. }
            | StaticOperation::ModifyPowerToughnessByOpponentCounters { .. }
            | StaticOperation::ModifyPowerToughnessByOwnCounters { .. }
            | StaticOperation::ModifyPowerToughnessByOtherControlledSubtype { .. }
            | StaticOperation::ModifyAttachedPowerToughnessHalfControllerBasicLands(_)
            | StaticOperation::ModifyAttachedPowerToughnessSnowLands
            | StaticOperation::SetConstantBasePowerToughness { .. }
            | StaticOperation::SetConstantBasePower { .. }
            | StaticOperation::SetConstantBaseToughness { .. }
            | StaticOperation::SetBasePowerToughnessByValue { .. }
            | StaticOperation::SetBasePowerByValue { .. }
            | StaticOperation::SetBaseToughnessByValue { .. }
            | StaticOperation::SetBasePowerToughnessToManaValue
            | StaticOperation::SetBasePowerToughnessToCounterCount { .. }
    ) {
        return true;
    }
    // A requirement to be blocked is read as blockers are declared, and that
    // read asks the guard in each of its forms (rules 509.1c and 611.3a).
    if matches!(
        operation,
        StaticOperation::MustBeBlockedIfAble
            | StaticOperation::MustBeBlockedByAllAble
            | StaticOperation::MustBeBlockedByAllFlying
            | StaticOperation::RequiredBlockers { .. }
            | StaticOperation::DraggedAttackers { .. }
            | StaticOperation::RequiredCompanion { .. }
    ) {
        return true;
    }
    // A rule under a guard program: each reader of the rule asks it.
    if crate::asks_guard_where_read(operation) {
        return matches!(condition.quantifier, PermanentSetQuantifier::Program(_));
    }
    // The engine answers the condition of a change of types or colors after
    // the changes that it depends on (rule 613.8). A program then reads what
    // layers 1 to 5 leave.
    matches!(
        operation,
        StaticOperation::ChangeSelectedCardTypes { .. }
            | StaticOperation::ChangeToSourceChosenSubtype { .. }
            | StaticOperation::SetCreatureTypesFromSet { .. }
            | StaticOperation::GrantSelectedSupertype(_)
            | StaticOperation::RemoveSelectedSupertype(_)
            | StaticOperation::SetBasicLandType(_)
            | StaticOperation::SetNonbasicLandType(_)
            | StaticOperation::SetAttachedChosenBasicLandType
            | StaticOperation::AnimateBasicLand { .. }
            | StaticOperation::AnimateNoncreatureArtifactManaValue { .. }
            | StaticOperation::SetColorSet(_)
            | StaticOperation::AddColorSet(_)
            | StaticOperation::AddSourceChosenColor
            | StaticOperation::SetToSourceChosenColor
    ) && if let PermanentSetQuantifier::Program(program) = condition.quantifier {
        catalog
            .program(program)
            .is_some_and(crate::guards_static_ability)
    } else {
        true
    }
}
