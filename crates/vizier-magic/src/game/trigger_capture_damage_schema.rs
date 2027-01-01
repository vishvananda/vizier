//! Exhaustive recipient capture shapes for damage observation subjects.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::TypedValue;
use vizier_content_magic::{
    TargetObjectDomain, TargetPredicate, TriggerDefinition, TriggerSubject,
};
use vizier_rules::{ObjectPredicate, ObjectStateFact};

pub(super) fn valid(
    trigger: &TriggerDefinition,
    values: &[TypedValue],
    captures_amount: bool,
    object_subject: bool,
) -> bool {
    use TypedValue::{Integer, Object, Player};
    let amount = || matches!(values, [Player(_), Integer(n)] if n.get() > 0);
    let player = || matches!(values, [Player(_)]);
    let player_filter = || {
        matches!(
            trigger.object_filter.as_ref(),
            Some(
                TargetPredicate::Player
                    | TargetPredicate::PlayerOrPlaneswalker
                    | TargetPredicate::OpponentPlayer
            )
        )
    };
    match trigger.subject {
        TriggerSubject::ControlledCreatureTokensCombatDamage
        | TriggerSubject::AttachedObjectCombatDamage => {
            trigger.object_filter == Some(TargetPredicate::Player) && amount()
        }
        TriggerSubject::Source => {
            if trigger.object_filter.is_none() || captures_amount && player_filter() {
                amount()
            } else {
                player_filter() && player()
            }
        }
        TriggerSubject::SourceCombatDamage => {
            player_filter() && if captures_amount { amount() } else { player() }
        }
        TriggerSubject::AttachedCreatureCombatDamage
        | TriggerSubject::AttachedCombatDamageRecipient => player_filter() && player(),
        TriggerSubject::AttachedCreatureDamage => player_filter() && amount(),
        TriggerSubject::ControlledCreatureSubtypeCombatDamage(_)
        | TriggerSubject::ControlledCreatureCombatDamage => {
            trigger.object_filter == Some(TargetPredicate::Player)
                && match (object_subject, captures_amount) {
                    (true, true) => matches!(values, [Object(_), Integer(n)] if n.get() > 0),
                    (true, false) => matches!(values, [Object(_)]),
                    (false, true) => amount(),
                    (false, false) => player(),
                }
        }
        TriggerSubject::MatchingDamage(watch) => {
            matches!(
                trigger.object_filter.as_ref(),
                None | Some(TargetPredicate::ObjectMatching {
                    domain: TargetObjectDomain::Permanent,
                    ..
                })
            ) && watched(
                values,
                watch.stores_player(),
                object_subject,
                captures_amount,
            )
        }
        TriggerSubject::ControlledEnchantedCreatureCombatDamage => {
            trigger.object_filter == Some(TargetPredicate::Player) && player()
        }
        TriggerSubject::DamageRecipientAttachedObject => {
            trigger.object_filter.is_none()
                && matches!(values, [Object(_), Integer(n)] if n.get() > 0)
        }
        TriggerSubject::AttachedDamageRecipientObject => {
            matches!(
                trigger.object_filter,
                Some(TargetPredicate::PermanentTypes(_))
            ) && matches!(values, [Object(_)])
        }
        TriggerSubject::EnchantedCreatureCombatDamage => {
            trigger.object_filter == Some(TargetPredicate::Player)
                && matches!(values, [TypedValue::Object(_)])
        }
        TriggerSubject::AttachedObject => {
            if matches!(trigger.object_filter.as_ref(), Some(TargetPredicate::PermanentTypes(types)) if types.len() == 1)
                && trigger.captures == [vizier_content_magic::TriggerCapture::DamageRecipientObject]
            {
                matches!(values, [Player(_), Integer(n), Object(_)] if n.get() > 0)
            } else {
                (trigger.object_filter.is_none()
                    || trigger.object_filter == Some(TargetPredicate::Player)
                    || (trigger.object_filter == Some(TargetPredicate::OpponentPlayer)
                        && trigger.controller_scope
                            == vizier_content_magic::TriggerControllerScope::SourceController))
                    && if object_subject {
                        matches!(values, [Object(_), Integer(n)] if n.get() > 0)
                    } else {
                        amount()
                    }
            }
        }
        // The Ring emblem watches the damage of the Ring-bearer and keeps no
        // value of it (rule 701.54c).
        TriggerSubject::Any if watches_ring_bearer(trigger) => values.is_empty(),
        TriggerSubject::Any => {
            matches!(
                trigger.object_filter.as_ref(),
                Some(TargetPredicate::SpellOrCreatureColors(_))
            ) && amount()
        }
        TriggerSubject::DamageRecipientSource if captures_amount => {
            trigger.object_filter.is_none() && matches!(values, [Integer(n)] if n.get() > 0)
        }
        TriggerSubject::DamageRecipientSource | TriggerSubject::DamagedAttachedObject => {
            trigger.object_filter.is_none() && values.is_empty()
        }
        TriggerSubject::DamageRecipientController => {
            trigger.object_filter.is_none() && matches!(values, [Integer(n)] if n.get() > 0)
        }
        TriggerSubject::AttachedObjectMatching
        | TriggerSubject::EnteredTappedPermanent
        | TriggerSubject::SourceOrMatching
        | TriggerSubject::TokenCreatedBySource
        | TriggerSubject::DamagedBySourceThisTurn
        | TriggerSubject::DamagedByAttachedSourceThisTurn
        | TriggerSubject::LoneAttacker
        | TriggerSubject::SourceWithGreaterPowerAttacker
        | TriggerSubject::SourceAttackingMostLifePlayer
        | TriggerSubject::SourceAttackingAlone
        | TriggerSubject::SourceWithTwoOtherAttackers
        | TriggerSubject::CombatAttacker
        | TriggerSubject::AttackerAgainstController
        | TriggerSubject::CombatBlocker
        | TriggerSubject::EachBlockedAttacker { .. }
        | TriggerSubject::EachBlockingCreature { .. }
        | TriggerSubject::AttachedAttacker
        | TriggerSubject::AttacksAttachedPlayer
        | TriggerSubject::AttacksAttachedOrSourcePlayer
        | TriggerSubject::PlayerAttacksSourceController
        | TriggerSubject::SimultaneousMatching
        | TriggerSubject::OtherPlayerStep
        | TriggerSubject::TargetedPlayer => false,
    }
}

fn watches_ring_bearer(trigger: &TriggerDefinition) -> bool {
    matches!(
        trigger.object_filter.as_ref(),
        Some(TargetPredicate::ObjectMatching {
            domain: TargetObjectDomain::Permanent,
            predicate: ObjectPredicate::State(ObjectStateFact::RingBearer),
            ..
        })
    )
}

/// The list of a damage watch: its player, the object that the program names
/// and the total, each only when stored.
fn watched(values: &[TypedValue], player: bool, object: bool, amount: bool) -> bool {
    let mut rest = values;
    if player {
        let [TypedValue::Player(_), tail @ ..] = rest else {
            return false;
        };
        rest = tail;
    }
    if object {
        let [TypedValue::Object(_), tail @ ..] = rest else {
            return false;
        };
        rest = tail;
    }
    if amount {
        matches!(rest, [TypedValue::Integer(n)] if n.get() > 0)
    } else {
        rest.is_empty()
    }
}
