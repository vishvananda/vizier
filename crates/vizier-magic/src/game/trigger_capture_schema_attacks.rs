//! Public capture shape for attacker and blocker observations.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::linked_combat_pair;
use crate::state::TypedValue;
use vizier_content_magic::{
    AbilityDefinition, DefinitionCatalog, TriggerDefinition, TriggerEventKind, TriggerSubject,
};

pub(super) fn matches(
    event: TriggerEventKind,
    trigger: &TriggerDefinition,
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> bool {
    use TypedValue::{Integer, Object, Player};
    if event == TriggerEventKind::AttackersDeclared
        && vizier_content_magic::destroys_nonattackers_from_observed_group(catalog, ability)
    {
        let [Player(_), members @ ..] = values else {
            return false;
        };
        return !members.is_empty()
            && members.len() <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
            && members.iter().enumerate().all(|(index, member)| {
                matches!(member, Object(_)) && !members[..index].contains(member)
            });
    }
    // The observer keeps the described permanent for "it".
    if trigger.described_subject().is_some() {
        // An attack also keeps the defending player of that attacker.
        let defender = event.names_attackers()
            && trigger.captures == [vizier_content_magic::TriggerCapture::DefendingPlayer];
        return trigger.event == event
            && if defender {
                matches!(values, [Object(_), Player(_)])
            } else {
                matches!(values, [Object(_)])
            };
    }
    if event == TriggerEventKind::BecomesBlocked
        && trigger.subject == TriggerSubject::AttachedObject
        && trigger.additional_events.is_empty()
        && trigger.captures.is_empty()
        && ability
            .traits
            .contains(&vizier_content_magic::AbilityTrait::UsesAttachedObject)
    {
        return matches!(values, [Object(_)]);
    }
    // The attached observer always records the public defender, even
    // when this resolution program does not consume a player input.
    if event == TriggerEventKind::AttackerUnblocked
        && trigger.subject == TriggerSubject::AttachedObject
        && trigger.additional_events.is_empty()
        && trigger.captures.is_empty()
        && ability
            .traits
            .contains(&vizier_content_magic::AbilityTrait::UsesAttachedObject)
        && let Some(program) = ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
    {
        if vizier_content_magic::unblocked_assignment_and_discard::is_program(program)
            || (vizier_content_magic::attached_combat_power_damage_program::observes_attached_attacker(
                ability,
            ) && vizier_content_magic::attached_combat_power_damage_program::decode(program)
                .is_some())
        {
            return matches!(values, [Player(_), Object(_)]);
        }
        return matches!(values, [Player(_)]);
    }
    if matches!(
        event,
        TriggerEventKind::AttackersDeclared | TriggerEventKind::BecomesBlocking
    ) && trigger.subject == TriggerSubject::AttachedObject
        && ((trigger.event == TriggerEventKind::AttackersDeclared
            && (trigger.additional_events.is_empty()
                || trigger.additional_events == [TriggerEventKind::BecomesBlocking]))
            || ((trigger.event == event || trigger.additional_events.contains(&event))
                && trigger.object_filter.is_none()))
        && trigger.captures.is_empty()
        && ability
            .traits
            .contains(&vizier_content_magic::AbilityTrait::UsesAttachedObject)
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some()
    {
        return matches!(values, [Object(_)]);
    }
    if event == TriggerEventKind::BecomesBlocking && linked_combat_pair(ability, catalog) {
        return matches!(values, [Object(_)]);
    }
    if event == TriggerEventKind::AttackersDeclared
        && trigger.subject == TriggerSubject::Source
        && trigger.captures.is_empty()
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .and_then(vizier_content_magic::attachment_counter_token::parameters)
            .is_some()
    {
        return matches!(values, [Object(_)]);
    }
    match trigger.subject {
        TriggerSubject::LoneAttacker | TriggerSubject::AttackerAgainstController => {
            event == TriggerEventKind::AttackersDeclared && matches!(values, [Object(_)])
        }
        TriggerSubject::AttachedCreatureDamage => {
            event == TriggerEventKind::Damage
                && matches!(values, [Player(_), Integer(n)] if n.get() > 0)
        }
        TriggerSubject::AttachedCreatureCombatDamage => {
            event == TriggerEventKind::Damage && matches!(values, [Player(_)])
        }
        TriggerSubject::AttacksAttachedPlayer => {
            event == TriggerEventKind::AttackersDeclared
                && trigger.captures.as_slice()
                    == [vizier_content_magic::TriggerCapture::DefendingPlayer]
                && matches!(values, [Player(_)])
        }
        TriggerSubject::PlayerAttacksSourceController => {
            event == TriggerEventKind::AttackersDeclared
                && trigger.captures.as_slice()
                    == [vizier_content_magic::TriggerCapture::AttackingPlayer]
                && matches!(values, [Player(_)])
        }
        TriggerSubject::AttacksAttachedOrSourcePlayer => {
            event == TriggerEventKind::AttackersDeclared && values.is_empty()
        }
        TriggerSubject::EachBlockedAttacker { .. } => {
            event == TriggerEventKind::CombatBlock && pair_capture(&trigger.captures, values, true)
        }
        TriggerSubject::EachBlockingCreature { .. } => {
            event == TriggerEventKind::CombatBlock && pair_capture(&trigger.captures, values, false)
        }
        TriggerSubject::OtherPlayerStep | TriggerSubject::TargetedPlayer => false,
        // The trigger of a whole declaration keeps no member of it.
        TriggerSubject::SimultaneousMatching => {
            matches!(
                event,
                TriggerEventKind::AttackersDeclared
                    | TriggerEventKind::AttackerUnblocked
                    | TriggerEventKind::BecomesBlocking
                    | TriggerEventKind::BecomesBlocked
            ) && if trigger.captures.is_empty() {
                values.is_empty()
            } else {
                matches!(values, [Player(_)])
            }
        }
        TriggerSubject::AttachedDamageRecipientObject
        | TriggerSubject::AttachedCombatDamageRecipient
        | TriggerSubject::DamagedAttachedObject
        | TriggerSubject::AttachedObjectMatching
        | TriggerSubject::DamageRecipientAttachedObject
        | TriggerSubject::AttachedObjectCombatDamage
        | TriggerSubject::EnchantedCreatureCombatDamage
        | TriggerSubject::DamagedByAttachedSourceThisTurn
        | TriggerSubject::ControlledCreatureSubtypeCombatDamage(_)
        | TriggerSubject::ControlledCreatureCombatDamage
        | TriggerSubject::ControlledEnchantedCreatureCombatDamage
        | TriggerSubject::ControlledCreatureTokensCombatDamage
        | TriggerSubject::MatchingDamage(_)
        | TriggerSubject::Any
        | TriggerSubject::EnteredTappedPermanent
        | TriggerSubject::Source
        | TriggerSubject::SourceOrMatching
        | TriggerSubject::SourceCombatDamage
        | TriggerSubject::TokenCreatedBySource
        | TriggerSubject::AttachedObject
        | TriggerSubject::DamagedBySourceThisTurn
        | TriggerSubject::DamageRecipientSource
        | TriggerSubject::DamageRecipientController
        | TriggerSubject::SourceWithGreaterPowerAttacker
        | TriggerSubject::SourceAttackingMostLifePlayer
        | TriggerSubject::SourceAttackingAlone
        | TriggerSubject::SourceWithTwoOtherAttackers
        | TriggerSubject::CombatAttacker
        | TriggerSubject::CombatBlocker
        | TriggerSubject::AttachedAttacker => {
            if matches!(
                trigger.captures.as_slice(),
                [vizier_content_magic::TriggerCapture::DefendingPlayer
                    | vizier_content_magic::TriggerCapture::AttackingPlayer]
            ) {
                matches!(values, [Player(_)])
            } else {
                values.is_empty()
            }
        }
    }
}

/// The first slot is the opposite member. When the body names its own
/// combatant too, that first slot must alias the correct side even after
/// departure. The two combatants cannot be the same object.
fn pair_capture(
    captures: &[vizier_content_magic::TriggerCapture],
    values: &[TypedValue],
    subject_attacks: bool,
) -> bool {
    use TypedValue::Object;
    if captures.is_empty() {
        return matches!(values, [Object(_)]);
    }
    let [Object(other), Object(attacker), Object(blocker)] = values else {
        return false;
    };
    let opposite = if subject_attacks { blocker } else { attacker };
    captures == [vizier_content_magic::TriggerCapture::BlockPairMembers]
        && attacker != blocker
        && other == opposite
}

#[test]
fn pair_capture_refuses_swapped_or_aliased_members() {
    use crate::state::ObjectReference;
    use vizier_core::ObjectId;
    let captures = [vizier_content_magic::TriggerCapture::BlockPairMembers];
    let object = |n| TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(n, 1)));
    let pair = [object(1), object(1), object(2)];
    assert!(pair_capture(&captures, &pair, false));
    assert!(!pair_capture(&captures, &pair, true));
    assert!(!pair_capture(&captures, &pair[..2], false));
    assert!(!pair_capture(
        &captures,
        &[object(1), object(1), object(1)],
        false
    ));
    assert!(!pair_capture(&[], &pair, false));
    assert!(pair_capture(&[], &pair[..1], true));
}
