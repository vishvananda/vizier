use crate::{
    DefinitionCatalog, StaticContribution, StaticOperation, decode_static_operations,
    decode_static_restriction,
};

/// A contribution's program has a canonical shape. It names a value program
/// exactly when it multiplies by a counted value or reads a set of objects,
/// and that program reads only what earlier layers settle.
pub(crate) fn valid(contribution: &StaticContribution, catalog: &DefinitionCatalog) -> bool {
    let Some(program) = catalog.program(contribution.program) else {
        return false;
    };
    let operations = decode_static_operations(program);
    if operations.is_err() {
        // A devotion bonus belongs directly to a permanent's controller.
        // It cannot be a contribution selected over another permanent.
        if !decode_static_restriction(program).is_ok_and(|rule| {
            !matches!(
                rule,
                crate::StaticRestriction::ControllerDevotionBonus { .. }
            )
        }) {
            return false;
        }
    }
    // A combat cost may state the price of one and count how many.
    let charges = operations.as_ref().is_ok_and(|operations| {
        operations.iter().all(|operation| {
            matches!(
                operation,
                StaticOperation::CantAttackUnlessControllerPays { .. }
                    | StaticOperation::CantBlockUnlessControllerPays { .. }
                    | StaticOperation::CantAttackSourceControllerUnlessPaid { .. }
                    | StaticOperation::CantBlockSourceControllerUnlessPaid { .. }
            )
        })
    });
    // These changes apply in layer 7.
    let only_power_toughness = operations.as_ref().is_ok_and(|operations| {
        operations.iter().all(|operation| {
            matches!(
                operation,
                StaticOperation::ModifyPowerToughnessByValue { .. }
                    | StaticOperation::SetBasePowerToughnessByValue { .. }
                    | StaticOperation::DefinePowerToughnessByValue { .. }
                    | StaticOperation::SetBasePowerByValue { .. }
                    | StaticOperation::SetBaseToughnessByValue { .. }
            )
        })
    });
    // A value shared with an earlier operation cannot depend on 7b.
    let only_modifiers = operations.as_ref().is_ok_and(|operations| {
        operations.iter().all(|operation| {
            matches!(
                operation,
                StaticOperation::ModifyPowerToughnessByValue { .. }
            )
        })
    });
    let reads_a_value = operations.is_ok_and(|operations| {
        operations.iter().any(|operation| {
            matches!(
                operation,
                StaticOperation::ModifyPowerToughnessByValue { .. }
                    | StaticOperation::SetBasePowerToughnessByValue { .. }
                    | StaticOperation::DefinePowerToughnessByValue { .. }
                    | StaticOperation::GrantActivatedAbilitiesFromSet { .. }
                    | StaticOperation::GrantKeywordsFromSet { .. }
                    | StaticOperation::SetCreatureTypesFromSet { .. }
                    | StaticOperation::SetBasePowerByValue { .. }
                    | StaticOperation::SetBaseToughnessByValue { .. }
            )
        })
    });
    match contribution.value {
        None => !reads_a_value,
        Some(value) => {
            (reads_a_value || charges)
                && catalog.program(value.program).is_some_and(|program| {
                    // Only layer 7 can read the keywords that layer 6 set.
                    crate::guards_static_ability(program)
                        || !charges
                            && only_power_toughness
                            && if only_modifiers {
                                crate::counts_for_modifier(program)
                            } else {
                                crate::counts_for_power_toughness(program)
                            }
                })
        }
    }
}
