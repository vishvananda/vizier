//! Exhaustive recipient capture shapes for damage observation subjects.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::TypedValue;
use vizier_content_magic::{TargetPredicate, TriggerDefinition, TriggerSubject};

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
            if trigger.object_filter.is_none() {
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
        | TriggerSubject::ControlledEnchantedCreatureCombatDamage => {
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
        TriggerSubject::Any => {
            matches!(
                trigger.object_filter.as_ref(),
                Some(TargetPredicate::SpellOrCreatureColors(_))
            ) && amount()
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
        | TriggerSubject::SourceWithTwoOtherAttackers
        | TriggerSubject::CombatAttacker
        | TriggerSubject::AttackerAgainstController
        | TriggerSubject::CombatBlocker
        | TriggerSubject::AttacksAttachedPlayer
        | TriggerSubject::AttacksAttachedOrSourcePlayer
        | TriggerSubject::PlayerAttacksSourceController => false,
    }
}
