//! Lower trigger observation metadata once at the catalog boundary.
use super::{CatalogError, SemanticRegistries, registry_id};

pub(super) fn lower(
    registries: &SemanticRegistries,
    condition: &crate::TriggerObservationCondition,
) -> Result<vizier_content_magic::TriggerObservationCondition, CatalogError> {
    match condition {
        // The parent trigger builder interns this authoring-only source filter
        // into its typed catalog subject. It must never be lowered standalone.
        crate::TriggerObservationCondition::ControlledCombatDamageSourceSubtype(_)
        | crate::TriggerObservationCondition::OnceEachTurn(_) => Err(CatalogError::InvalidReference),
        crate::TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(threshold) => Ok(
            vizier_content_magic::TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(
                *threshold,
            ),
        ),
        crate::TriggerObservationCondition::HauntedCreatureDies => {
            Ok(vizier_content_magic::TriggerObservationCondition::HauntedCreatureDies)
        }
        crate::TriggerObservationCondition::FromSourceControllersZone => {
            Ok(vizier_content_magic::TriggerObservationCondition::FromSourceControllersZone)
        }
        crate::TriggerObservationCondition::ToSourceControllersZone => {
            Ok(vizier_content_magic::TriggerObservationCondition::ToSourceControllersZone)
        }
        crate::TriggerObservationCondition::SpellCastOutsideHand => {
            Ok(vizier_content_magic::TriggerObservationCondition::SpellCastOutsideHand)
        }
        crate::TriggerObservationCondition::OnlyOnceEachTurn => {
            Ok(vizier_content_magic::TriggerObservationCondition::OnlyOnceEachTurn)
        }
        crate::TriggerObservationCondition::SpellManaValueParity { odd } => {
            Ok(vizier_content_magic::TriggerObservationCondition::SpellManaValueParity { odd: *odd })
        }
        crate::TriggerObservationCondition::SpellManaValueAtMost(maximum) => {
            Ok(vizier_content_magic::TriggerObservationCondition::SpellManaValueAtMost(*maximum))
        }
        crate::TriggerObservationCondition::SpellCardProperty(property) => {
            Ok(vizier_content_magic::TriggerObservationCondition::SpellCardProperty(*property))
        }
        crate::TriggerObservationCondition::PermanentSet(condition) => {
            crate::compiler_permanent_condition::lower(registries, condition)
                .map(vizier_content_magic::TriggerObservationCondition::PermanentSet)
        }
        crate::TriggerObservationCondition::SourceHasKeyword(keyword) => Ok(
            vizier_content_magic::TriggerObservationCondition::SourceHasKeyword(registry_id(
                &registries.keywords,
                keyword.oracle_name(),
            )?),
        ),
        crate::TriggerObservationCondition::SourceSaddled => {
            Ok(vizier_content_magic::TriggerObservationCondition::SourceSaddled)
        }
        crate::TriggerObservationCondition::SpellTargetsPermanentTypes(types) => Ok(
            vizier_content_magic::TriggerObservationCondition::SpellTargetsPermanentTypes(
                super::card_type_ids(registries, types)?,
            ),
        ),
        crate::TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(threshold) => {
            Ok(
                vizier_content_magic::TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(
                    *threshold,
                ),
            )
        }
        crate::TriggerObservationCondition::FriendlyTargetOrdinal(ordinal) => {
            Ok(vizier_content_magic::TriggerObservationCondition::FriendlyTargetOrdinal(*ordinal))
        }
        crate::TriggerObservationCondition::DrawOrdinal(ordinal) => Ok(
            vizier_content_magic::TriggerObservationCondition::DrawOrdinal(*ordinal),
        ),
        crate::TriggerObservationCondition::QualifiedSpellCastOrdinal { qualifier, ordinal } => {
            Ok(vizier_content_magic::TriggerObservationCondition::QualifiedSpellCastOrdinal {
                qualifier: *qualifier,
                ordinal: *ordinal,
            })
        }
        crate::TriggerObservationCondition::SpellCastOrdinal(ordinal) => {
            Ok(vizier_content_magic::TriggerObservationCondition::SpellCastOrdinal(*ordinal))
        }
    }
}
