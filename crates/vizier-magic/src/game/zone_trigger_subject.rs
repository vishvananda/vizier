#![forbid(clippy::wildcard_enum_match_arm)]
//! Typed subject predicates for zone-change triggers.

use super::query::RulesQuery;
use vizier_content_magic::TriggerSubject;
use vizier_core::ObjectId;

use crate::state::{LastKnownId, ObjectReference, RelationEndpoint, RelationKind};

pub(super) fn matches(
    query: RulesQuery<'_>,
    subject: TriggerSubject,
    source: &ObjectReference,
    source_object: ObjectId,
    observed: ObjectId,
    observed_lki: Option<LastKnownId>,
    is_source: bool,
) -> bool {
    match subject {
        TriggerSubject::Any
        | TriggerSubject::SimultaneousMatching
        | TriggerSubject::EnteredTappedPermanent
        | TriggerSubject::SourceOrMatching => true,
        TriggerSubject::Source => is_source,
        TriggerSubject::TokenCreatedBySource => super::object_provenance::created_by(
            query,
            &observed_lki.map_or(ObjectReference::Live(observed), ObjectReference::LastKnown),
            source,
        )
        .unwrap_or(false),
        TriggerSubject::AttachedObject | TriggerSubject::AttachedObjectMatching => {
            observed_lki.is_some_and(|lki| attached(query, source_object, observed, lki))
        }
        TriggerSubject::DamagedBySourceThisTurn => observed_lki.is_some_and(|lki| {
            super::damage_history::matches(query, source, &ObjectReference::LastKnown(lki))
        }),
        TriggerSubject::DamagedByAttachedSourceThisTurn => observed_lki.is_some_and(|lki| {
            super::query::attached_object_for_reference(query, source).is_some_and(|attached| {
                super::damage_history::matches(
                    query,
                    &ObjectReference::Live(attached),
                    &ObjectReference::LastKnown(lki),
                )
            })
        }),
        TriggerSubject::AttachedDamageRecipientObject
        | TriggerSubject::AttachedCombatDamageRecipient
        | TriggerSubject::DamagedAttachedObject
        | TriggerSubject::AttachedCreatureCombatDamage
        | TriggerSubject::AttachedCreatureDamage
        | TriggerSubject::DamageRecipientAttachedObject
        | TriggerSubject::AttachedObjectCombatDamage
        | TriggerSubject::EnchantedCreatureCombatDamage
        | TriggerSubject::ControlledCreatureSubtypeCombatDamage(_)
        | TriggerSubject::ControlledCreatureCombatDamage
        | TriggerSubject::ControlledEnchantedCreatureCombatDamage
        | TriggerSubject::ControlledCreatureTokensCombatDamage
        | TriggerSubject::MatchingDamage(_)
        | TriggerSubject::DamageRecipientSource
        | TriggerSubject::DamageRecipientController
        | TriggerSubject::SourceCombatDamage
        | TriggerSubject::AttackerAgainstController
        | TriggerSubject::CombatAttacker
        | TriggerSubject::CombatBlocker
        | TriggerSubject::EachBlockedAttacker { .. }
        | TriggerSubject::EachBlockingCreature { .. }
        | TriggerSubject::AttachedAttacker
        | TriggerSubject::LoneAttacker
        | TriggerSubject::SourceWithGreaterPowerAttacker
        | TriggerSubject::SourceAttackingMostLifePlayer
        | TriggerSubject::SourceAttackingAlone
        | TriggerSubject::SourceWithTwoOtherAttackers
        | TriggerSubject::AttacksAttachedPlayer
        | TriggerSubject::AttacksAttachedOrSourcePlayer
        | TriggerSubject::PlayerAttacksSourceController
        | TriggerSubject::OtherPlayerStep
        | TriggerSubject::TargetedPlayer => false,
    }
}

fn attached(
    query: RulesQuery<'_>,
    source: ObjectId,
    observed: ObjectId,
    observed_lki: LastKnownId,
) -> bool {
    query.last_known(observed_lki).is_some_and(|last_known| {
        last_known.relations.iter().any(|relation| {
            relation.kind == RelationKind::Attachment
                && relation.from == RelationEndpoint::Object(source)
                && relation.to == RelationEndpoint::Object(observed)
        })
    })
}

/// The source branch bypasses only the object filter and controller scope;
/// event, zone, reason, and source-exclusion tests still apply normally.
/// An attached-object reference is already bound: its printed noun is
/// descriptive (CR 303.4m), while controller qualifications still apply.
pub(super) fn matches_filter_scope(
    subject: TriggerSubject,
    is_source: bool,
    filter_matches: bool,
    controller_matches: bool,
) -> bool {
    (subject == TriggerSubject::SourceOrMatching && is_source)
        || ((subject == TriggerSubject::AttachedObject || filter_matches) && controller_matches)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn attached_reference_does_not_reselect_its_descriptive_type() {
        // A formerly enchanted Forest can become an Island during resolution,
        // before state-based actions remove its Aura. The reference still binds.
        assert!(matches_filter_scope(
            TriggerSubject::AttachedObject,
            false,
            false,
            true
        ));
        assert!(!matches_filter_scope(
            TriggerSubject::Any,
            false,
            false,
            true
        ));
        assert!(!matches_filter_scope(
            TriggerSubject::AttachedObject,
            false,
            false,
            false
        ));
    }

    pub(crate) fn source_union_bypasses_only_its_filtered_branch() {
        for filter in [false, true] {
            for controller in [false, true] {
                assert!(matches_filter_scope(
                    TriggerSubject::SourceOrMatching,
                    true,
                    filter,
                    controller
                ));
                assert_eq!(
                    matches_filter_scope(
                        TriggerSubject::SourceOrMatching,
                        false,
                        filter,
                        controller
                    ),
                    filter && controller
                );
                assert_eq!(
                    matches_filter_scope(TriggerSubject::Any, true, filter, controller),
                    filter && controller
                );
                assert_eq!(
                    matches_filter_scope(TriggerSubject::Source, true, filter, controller),
                    filter && controller
                );
            }
        }
    }
}
