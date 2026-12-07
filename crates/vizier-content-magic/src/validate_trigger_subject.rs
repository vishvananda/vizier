//! Admission of trigger event and observation subject combinations.
#[path = "validate_attached_damage_subject.rs"]
mod attached_damage_subject;
use super::{AbilityDefinition, AbilityLinkRole, AbilityTrait, AbilityZone};

pub(super) fn valid_trigger_subject(
    ability: &AbilityDefinition,
    trigger: &crate::TriggerDefinition,
) -> bool {
    if trigger.observes(crate::TriggerEventKind::RoomDoorUnlocked) {
        return trigger.event == crate::TriggerEventKind::RoomDoorUnlocked
            && trigger.additional_events.is_empty()
            && trigger.subject == crate::TriggerSubject::Source
            && trigger.controller_scope == crate::TriggerControllerScope::SourceController
            && trigger.object_filter.is_none()
            && trigger.observation_condition.is_none()
            && trigger.intervening_condition.is_none()
            && trigger.condition_program.is_none()
            && trigger.captures.is_empty();
    }
    if trigger.observes(crate::TriggerEventKind::TurnsFaceUp) {
        return trigger.event == crate::TriggerEventKind::TurnsFaceUp
            && trigger.additional_events.is_empty()
            && trigger.subject == crate::TriggerSubject::Source
            && trigger.controller_scope == crate::TriggerControllerScope::SourceController
            && trigger.object_filter.is_none()
            && trigger.observation_condition.is_none()
            && trigger.intervening_condition.is_none()
            && trigger.condition_program.is_none()
            && trigger.captures.is_empty();
    }
    if trigger.subject == crate::TriggerSubject::EnchantedCreatureCombatDamage {
        return trigger.event == crate::TriggerEventKind::Damage
            && trigger.additional_events.is_empty()
            && trigger.controller_scope == crate::TriggerControllerScope::Any
            && trigger.object_filter == Some(crate::TargetPredicate::Player)
            && trigger.captures.is_empty();
    }
    if trigger.subject == crate::TriggerSubject::AttachedDamageRecipientObject {
        return trigger.event == crate::TriggerEventKind::Damage
            && trigger.additional_events.is_empty()
            && trigger.controller_scope == crate::TriggerControllerScope::Any
            && matches!(
                trigger.object_filter,
                Some(crate::TargetPredicate::PermanentTypes(_))
            );
    }
    if let Some(valid) = attached_damage_subject::valid(ability, trigger) {
        return valid;
    }
    if matches!(
        trigger.subject,
        crate::TriggerSubject::AttacksAttachedPlayer
            | crate::TriggerSubject::AttacksAttachedOrSourcePlayer
            | crate::TriggerSubject::PlayerAttacksSourceController
    ) {
        let capture_shape = (trigger.subject == crate::TriggerSubject::AttacksAttachedPlayer
            && trigger.captures == [crate::TriggerCapture::DefendingPlayer])
            || (trigger.subject == crate::TriggerSubject::AttacksAttachedOrSourcePlayer
                && trigger.captures.is_empty())
            || (trigger.subject == crate::TriggerSubject::PlayerAttacksSourceController
                && trigger.captures == [crate::TriggerCapture::AttackingPlayer]);
        return trigger.event == crate::TriggerEventKind::AttackersDeclared
            && trigger.additional_events.is_empty()
            && trigger.controller_scope == crate::TriggerControllerScope::Any
            && trigger.object_filter.is_none()
            && trigger.observation_condition.is_none()
            && ability.traits.contains(&AbilityTrait::UsesAttachedObject)
            && capture_shape;
    }
    if matches!(
        trigger.subject,
        crate::TriggerSubject::DamageRecipientAttachedObject
            | crate::TriggerSubject::AttachedObjectCombatDamage
    ) {
        let event_shape = (trigger.event == crate::TriggerEventKind::Damage
            && trigger.additional_events.is_empty())
            || (trigger.subject == crate::TriggerSubject::DamageRecipientAttachedObject
                && trigger.event == crate::TriggerEventKind::PermanentTapped
                && trigger.additional_events == [crate::TriggerEventKind::Damage]);
        return event_shape
            && trigger.controller_scope == crate::TriggerControllerScope::Any
            && trigger.captures.is_empty()
            && trigger.object_filter
                == if trigger.subject == crate::TriggerSubject::AttachedObjectCombatDamage {
                    Some(crate::TargetPredicate::Player)
                } else {
                    None
                }
            && trigger.observation_condition.is_none();
    }
    if matches!(
        trigger.subject,
        crate::TriggerSubject::AttachedCreatureCombatDamage
            | crate::TriggerSubject::AttachedCreatureDamage
    ) {
        return trigger.event == crate::TriggerEventKind::Damage
            && trigger.additional_events.is_empty()
            && trigger.controller_scope == crate::TriggerControllerScope::SourceController
            && matches!(
                trigger.object_filter,
                Some(crate::TargetPredicate::Player | crate::TargetPredicate::OpponentPlayer)
            );
    }
    if trigger.subject == crate::TriggerSubject::AttackerAgainstController {
        return trigger.event == crate::TriggerEventKind::AttackersDeclared
            && trigger.additional_events.is_empty()
            && trigger.controller_scope == crate::TriggerControllerScope::Any
            && trigger.captures.is_empty()
            && trigger.object_filter.is_none()
            && trigger.observation_condition.is_none();
    }
    if matches!(
        trigger.subject,
        crate::TriggerSubject::ControlledCreatureSubtypeCombatDamage(_)
    ) {
        return trigger.event == crate::TriggerEventKind::Damage
            && trigger.additional_events.is_empty()
            && trigger.controller_scope == crate::TriggerControllerScope::SourceController
            && trigger.object_filter == Some(crate::TargetPredicate::Player)
            && trigger.captures.is_empty()
            && trigger.observation_condition.is_none()
            && trigger.intervening_condition.is_none()
            && trigger.condition_program.is_none()
            && !trigger.exclude_source;
    }
    if matches!(
        trigger.subject,
        crate::TriggerSubject::ControlledCreatureTokensCombatDamage
            | crate::TriggerSubject::ControlledEnchantedCreatureCombatDamage
    ) {
        return trigger.event == crate::TriggerEventKind::Damage
            && trigger.additional_events.is_empty()
            && trigger.controller_scope == crate::TriggerControllerScope::SourceController
            && trigger.object_filter == Some(crate::TargetPredicate::Player);
    }
    if matches!(
        trigger.subject,
        crate::TriggerSubject::SourceWithTwoOtherAttackers
            | crate::TriggerSubject::SourceWithGreaterPowerAttacker
            | crate::TriggerSubject::SourceAttackingMostLifePlayer
    ) {
        return trigger.event == crate::TriggerEventKind::AttackersDeclared
            && trigger.additional_events.is_empty()
            && trigger.controller_scope == crate::TriggerControllerScope::Any;
    }
    ((matches!(trigger.event, crate::TriggerEventKind::ClassLevel(level) if level >= 2)
        || matches!(trigger.event, crate::TriggerEventKind::SagaChapter(chapter) if chapter > 0)
        || matches!(
            trigger.event,
            crate::TriggerEventKind::LastCounterRemoved(_)
                | crate::TriggerEventKind::DungeonRoomEntered(_)
        ))
        && trigger.subject == crate::TriggerSubject::Source)
        || trigger.subject == crate::TriggerSubject::Any
        || (trigger.event == crate::TriggerEventKind::Reflexive
            && trigger.subject == crate::TriggerSubject::Source
            && ability
                .link
                .is_some_and(|link| link.role == AbilityLinkRole::Pair))
        || (trigger.event == crate::TriggerEventKind::MiracleRevealed
            && trigger.subject == crate::TriggerSubject::Source)
        || trigger.observes(crate::TriggerEventKind::ZoneChange)
        || (trigger.observes(crate::TriggerEventKind::SpellCast)
            && trigger.subject == crate::TriggerSubject::Source
            && ability.active_zones.zones == [AbilityZone::Stack])
        || (trigger.observes(crate::TriggerEventKind::AttackersDeclared)
            && trigger.subject == crate::TriggerSubject::LoneAttacker)
        || (trigger.observes(crate::TriggerEventKind::Damage)
            && matches!(
                trigger.subject,
                crate::TriggerSubject::Source
                    | crate::TriggerSubject::SourceCombatDamage
                    | crate::TriggerSubject::AttachedObject
                    | crate::TriggerSubject::AttachedObjectCombatDamage
                    | crate::TriggerSubject::DamageRecipientAttachedObject
                    | crate::TriggerSubject::DamageRecipientSource
                    | crate::TriggerSubject::DamageRecipientController
            ))
        || ((trigger.observes(crate::TriggerEventKind::AttackersDeclared)
            || trigger.observes(crate::TriggerEventKind::EnlistedAsAttacker)
            || trigger.observes(crate::TriggerEventKind::ExertedAsAttacker)
            || trigger.observes(crate::TriggerEventKind::BecomesBlocking)
            || trigger.observes(crate::TriggerEventKind::BecomesBlocked))
            && (trigger.subject == crate::TriggerSubject::Source
                || (trigger.event == crate::TriggerEventKind::BecomesBlocked
                    && trigger.subject == crate::TriggerSubject::AttachedObject
                    && ability.traits.contains(&AbilityTrait::UsesAttachedObject))
                || (trigger.subject == crate::TriggerSubject::CombatBlocker
                    && ability
                        .link
                        .is_some_and(|link| link.role == AbilityLinkRole::Pair))
                || (trigger.subject == crate::TriggerSubject::AttachedObject
                    && ability.traits.contains(&AbilityTrait::UsesAttachedObject))))
        || (trigger.observes(crate::TriggerEventKind::AttackerUnblocked)
            && matches!(
                trigger.subject,
                crate::TriggerSubject::Source
                    | crate::TriggerSubject::AttachedObject
                    | crate::TriggerSubject::CombatAttacker
            ))
        || (trigger.observes(crate::TriggerEventKind::StepOrPhase)
            && (trigger.subject == crate::TriggerSubject::Source
                || (trigger.subject == crate::TriggerSubject::AttachedObject
                    && ability.traits.contains(&AbilityTrait::UsesAttachedObject))))
        || (trigger.observes(crate::TriggerEventKind::ControllerChanged)
            && trigger.subject == crate::TriggerSubject::Source)
        || (trigger.observes(crate::TriggerEventKind::BecomesPlotted)
            && trigger.subject == crate::TriggerSubject::Source)
        || (trigger.observes(crate::TriggerEventKind::BecomesTarget)
            && trigger.subject == crate::TriggerSubject::Source)
        || (trigger.observes(crate::TriggerEventKind::BecomesUntapped)
            && trigger.subject == crate::TriggerSubject::Source
            && trigger.controller_scope == crate::TriggerControllerScope::SourceController)
        || (trigger.observes(crate::TriggerEventKind::PermanentTapped)
            && matches!(
                trigger.subject,
                crate::TriggerSubject::Source
                    | crate::TriggerSubject::AttachedObject
                    | crate::TriggerSubject::DamageRecipientAttachedObject
            ))
        || ((trigger.observes(crate::TriggerEventKind::CombatBlock)
            || trigger.observes(crate::TriggerEventKind::CreatureBlocks))
            && (matches!(
                trigger.subject,
                crate::TriggerSubject::CombatAttacker | crate::TriggerSubject::CombatBlocker
            ) || (trigger.subject == crate::TriggerSubject::AttachedObject
                && ability.traits.contains(&AbilityTrait::UsesAttachedObject))))
        || (trigger.observes(crate::TriggerEventKind::AbilityActivated)
            && trigger.subject == crate::TriggerSubject::Source)
        || (trigger.observes(crate::TriggerEventKind::AbilityActivated)
            && super::attached_activation_trigger::valid(
                trigger.event,
                trigger.subject,
                trigger.activation_cost_filter,
                trigger.activation_kind_filter,
                &trigger.captures,
                ability.traits.contains(&AbilityTrait::ManaAbility),
                ability.traits.contains(&AbilityTrait::UsesAttachedObject),
            ))
}

pub(super) fn valid_combat_role_trigger_shape(
    ability: &AbilityDefinition,
    trigger: &crate::TriggerDefinition,
) -> bool {
    if !trigger.observes(crate::TriggerEventKind::BecomesBlocking)
        && !trigger.observes(crate::TriggerEventKind::BecomesBlocked)
    {
        return true;
    }
    if trigger.condition_program.is_some()
        || trigger.controller_scope != crate::TriggerControllerScope::Any
    {
        return false;
    }
    match trigger.event {
        crate::TriggerEventKind::BecomesBlocking | crate::TriggerEventKind::BecomesBlocked => {
            (trigger.subject == crate::TriggerSubject::Source
                || (trigger.event == crate::TriggerEventKind::BecomesBlocked
                    && trigger.subject == crate::TriggerSubject::AttachedObject
                    && ability.traits.contains(&AbilityTrait::UsesAttachedObject))
                || (trigger.subject == crate::TriggerSubject::CombatBlocker
                    && ability
                        .link
                        .is_some_and(|link| link.role == AbilityLinkRole::Pair)))
                && trigger.additional_events.iter().all(|event| {
                    matches!(
                        event,
                        crate::TriggerEventKind::BecomesBlocking
                            | crate::TriggerEventKind::BecomesBlocked
                    )
                })
        }
        crate::TriggerEventKind::AttackersDeclared => {
            (trigger.subject == crate::TriggerSubject::Source
                || (trigger.subject == crate::TriggerSubject::AttachedObject
                    && ability.traits.contains(&AbilityTrait::UsesAttachedObject)))
                && trigger.additional_events == [crate::TriggerEventKind::BecomesBlocking]
        }
        _ => false,
    }
}
