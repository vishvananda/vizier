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
        | crate::TriggerObservationCondition::OnceEachTurn(_)
        | crate::TriggerObservationCondition::UseLimit(..)
        | crate::TriggerObservationCondition::AtEvent { .. } => Err(CatalogError::InvalidReference),
        crate::TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(threshold) => Ok(
            vizier_content_magic::TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(
                *threshold,
            ),
        ),
        crate::TriggerObservationCondition::DeclaredAttackersBeside { others, host } => {
            Ok(
                vizier_content_magic::TriggerObservationCondition::DeclaredAttackersBeside {
                    others: *others,
                    host: *host,
                },
            )
        }
        crate::TriggerObservationCondition::DeclaredAttackers {
            minimum,
            with_source,
        } => Ok(
            vizier_content_magic::TriggerObservationCondition::DeclaredAttackers {
                minimum: *minimum,
                with_source: *with_source,
            },
        ),
        crate::TriggerObservationCondition::AttackGroup {
            minimum,
            planeswalkers,
            defenders,
        } => Ok(
            vizier_content_magic::TriggerObservationCondition::AttackGroup {
                minimum: *minimum,
                planeswalkers: *planeswalkers,
                defenders: *defenders,
            },
        ),
        crate::TriggerObservationCondition::NotDeclaredAsAttacker => {
            Ok(vizier_content_magic::TriggerObservationCondition::NotDeclaredAsAttacker)
        }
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
        crate::TriggerObservationCondition::SpellCastFromHand => {
            Ok(vizier_content_magic::TriggerObservationCondition::SpellCastFromHand)
        }
        crate::TriggerObservationCondition::OnlyOnceEachTurn => {
            Ok(vizier_content_magic::TriggerObservationCondition::OnlyOnceEachTurn)
        }
        crate::TriggerObservationCondition::RecipientDamageEquals(amount) => Ok(
            vizier_content_magic::TriggerObservationCondition::RecipientDamageEquals(*amount),
        ),
        crate::TriggerObservationCondition::DamageEqualsToughness(predicate) => {
            super::target_predicate(registries, predicate).map(|predicate| {
                vizier_content_magic::TriggerObservationCondition::DamageEqualsToughness(Box::new(
                    predicate,
                ))
            })
        }
        crate::TriggerObservationCondition::DamagedPermanent(predicate) => {
            super::target_predicate(registries, predicate).map(|predicate| {
                vizier_content_magic::TriggerObservationCondition::DamagedPermanent(Box::new(
                    predicate,
                ))
            })
        }
        crate::TriggerObservationCondition::ActsOn(predicate) => Ok(
            vizier_content_magic::TriggerObservationCondition::ActsOn(
                predicate
                    .as_deref()
                    .map(|predicate| super::target_predicate(registries, predicate).map(Box::new))
                    .transpose()?,
            ),
        ),
        crate::TriggerObservationCondition::StackCause {
            kind,
            controller,
            spell,
        } => Ok(
            vizier_content_magic::TriggerObservationCondition::StackCause {
                kind: *kind,
                controller: *controller,
                spell: spell
                    .as_deref()
                    .map(|predicate| super::target_predicate(registries, predicate).map(Box::new))
                    .transpose()?,
            },
        ),
        crate::TriggerObservationCondition::CardPlayedFromExile => {
            Ok(vizier_content_magic::TriggerObservationCondition::CardPlayedFromExile)
        }
        crate::TriggerObservationCondition::CardPlayedOutsideHand => {
            Ok(vizier_content_magic::TriggerObservationCondition::CardPlayedOutsideHand)
        }
        crate::TriggerObservationCondition::CardPlayed => {
            Ok(vizier_content_magic::TriggerObservationCondition::CardPlayed)
        }
        crate::TriggerObservationCondition::SpellManaValueParity { odd } => {
            Ok(vizier_content_magic::TriggerObservationCondition::SpellManaValueParity { odd: *odd })
        }
        crate::TriggerObservationCondition::SpellManaValueAtMost(maximum) => {
            Ok(vizier_content_magic::TriggerObservationCondition::SpellManaValueAtMost(*maximum))
        }
        crate::TriggerObservationCondition::SpellManaValueAtLeast(minimum) => {
            Ok(vizier_content_magic::TriggerObservationCondition::SpellManaValueAtLeast(*minimum))
        }
        crate::TriggerObservationCondition::SpellNameInCasterGraveyard => {
            Ok(vizier_content_magic::TriggerObservationCondition::SpellNameInCasterGraveyard)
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
                super::targeted_permanent_type_ids(registries, types)?,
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
        crate::TriggerObservationCondition::ManaSpentReaches(amount) => Ok(
            vizier_content_magic::TriggerObservationCondition::ManaSpentReaches(*amount),
        ),
        crate::TriggerObservationCondition::FirstAttackThisTurn => {
            Ok(vizier_content_magic::TriggerObservationCondition::FirstAttackThisTurn)
        }
        crate::TriggerObservationCondition::FirstForObjectThisTurn => {
            Ok(vizier_content_magic::TriggerObservationCondition::FirstForObjectThisTurn)
        }
        crate::TriggerObservationCondition::CausedByOpponent => {
            Ok(vizier_content_magic::TriggerObservationCondition::CausedByOpponent)
        }
        crate::TriggerObservationCondition::CausedByOpponentToOwnZone => {
            Ok(vizier_content_magic::TriggerObservationCondition::CausedByOpponentToOwnZone)
        }
        crate::TriggerObservationCondition::CountersBy(scope) => {
            Ok(vizier_content_magic::TriggerObservationCondition::CountersBy(*scope))
        }
        crate::TriggerObservationCondition::LifeLostExactly(amount) => Ok(
            vizier_content_magic::TriggerObservationCondition::LifeLostExactly(*amount),
        ),
        crate::TriggerObservationCondition::CounterTotalReaches(total) => Ok(
            vizier_content_magic::TriggerObservationCondition::CounterTotalReaches(*total),
        ),
        crate::TriggerObservationCondition::LeavesWithoutDying => {
            Ok(vizier_content_magic::TriggerObservationCondition::LeavesWithoutDying)
        }
        crate::TriggerObservationCondition::OriginNotBattlefield => {
            Ok(vizier_content_magic::TriggerObservationCondition::OriginNotBattlefield)
        }
        crate::TriggerObservationCondition::Exploited => {
            Ok(vizier_content_magic::TriggerObservationCondition::Exploited)
        }
        crate::TriggerObservationCondition::ExceptFirstDrawOfDrawStep => {
            Ok(vizier_content_magic::TriggerObservationCondition::ExceptFirstDrawOfDrawStep)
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
        crate::TriggerObservationCondition::TurnSpellOrdinal { qualifier, ordinal } => {
            Ok(vizier_content_magic::TriggerObservationCondition::TurnSpellOrdinal {
                qualifier: *qualifier,
                ordinal: *ordinal,
            })
        }
        crate::TriggerObservationCondition::SpellCastOrdinal(ordinal) => {
            Ok(vizier_content_magic::TriggerObservationCondition::SpellCastOrdinal(*ordinal))
        }
    }
}
