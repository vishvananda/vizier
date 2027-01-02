//! Admission of trigger event and observation subject combinations.
#[path = "validate_attached_damage_subject.rs"]
mod attached_damage_subject;
use super::{AbilityDefinition, AbilityLinkRole, AbilityTrait, AbilityZone};

/// Events of one permanent that no other field describes.
const SOURCE_EVENTS: [crate::TriggerEventKind; 8] = [
    crate::TriggerEventKind::RoomDoorUnlocked,
    crate::TriggerEventKind::TurnsFaceUp,
    crate::TriggerEventKind::Transforms,
    crate::TriggerEventKind::PhasesIn,
    crate::TriggerEventKind::PhasesOut,
    crate::TriggerEventKind::Mutates,
    crate::TriggerEventKind::Specializes,
    crate::TriggerEventKind::AttractionVisited,
];

/// "When this creature becomes monstrous", with no other test.
fn becomes_monstrous(ability: &AbilityDefinition, trigger: &crate::TriggerDefinition) -> bool {
    trigger.event == crate::TriggerEventKind::BecomesMonstrous
        && trigger.additional_events.is_empty()
        && ability.active_zones.zones == [AbilityZone::Battlefield]
        && trigger.subject == crate::TriggerSubject::Source
        && trigger.controller_scope == crate::TriggerControllerScope::Any
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && trigger.object_filter.is_none()
        && trigger.observation_condition.is_none()
        && trigger.intervening_condition.is_none()
        && trigger.condition_program.is_none()
        && trigger.captures.is_empty()
}

/// A player who becomes a target: the controller scope names the player.
fn targeted_player(trigger: &crate::TriggerDefinition) -> bool {
    trigger.event == crate::TriggerEventKind::BecomesTarget
        && trigger.additional_events.is_empty()
        && matches!(
            trigger.controller_scope,
            crate::TriggerControllerScope::Any
                | crate::TriggerControllerScope::SourceController
                | crate::TriggerControllerScope::OpponentOfSourceController
        )
        && trigger.object_filter.is_none()
        && !trigger.exclude_source
        && (trigger.captures.is_empty()
            || trigger.captures == [crate::TriggerCapture::ActivatedStackAbility])
}

fn valid_craft_departure(ability: &AbilityDefinition, trigger: &crate::TriggerDefinition) -> bool {
    trigger.event == crate::TriggerEventKind::ZoneChange
        && trigger.additional_events.is_empty()
        && trigger.subject == crate::TriggerSubject::Source
        && trigger.from_zone == Some(AbilityZone::Battlefield)
        && trigger.to_zone == Some(AbilityZone::Exile)
        && ability.active_zones.zones == [AbilityZone::Battlefield]
        && trigger.controller_scope == crate::TriggerControllerScope::Any
        && trigger.activation_kind_filter == crate::TriggerActivationKindFilter::Any
        && trigger.activation_cost_filter == crate::TriggerActivationCostFilter::Any
        && !trigger.exclude_source
        && trigger.object_filter.is_none()
        && trigger.observation_condition.is_none()
}

fn final_chapter_subject(ability: &AbilityDefinition, trigger: &crate::TriggerDefinition) -> bool {
    trigger.event == crate::TriggerEventKind::FinalChapterTriggered
        && trigger.activation_kind_filter == crate::TriggerActivationKindFilter::Any
        && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Any
        && trigger.activation_cost_filter == crate::TriggerActivationCostFilter::Any
        && trigger.additional_events.is_empty()
        && ability.active_zones.zones == [AbilityZone::Battlefield]
        && matches!(
            trigger.subject,
            crate::TriggerSubject::Any | crate::TriggerSubject::Source
        )
        && trigger.controller_scope == crate::TriggerControllerScope::Any
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && !trigger.exclude_source
        && trigger.observation_condition.is_none()
        && trigger.captures.is_empty()
        && matches!(
            trigger.object_filter,
            None | Some(
                crate::TargetPredicate::PermanentTypes(_)
                    | crate::TargetPredicate::ObjectMatching {
                        domain: crate::TargetObjectDomain::Permanent,
                        ..
                    }
            )
        )
}

fn enchanted_combat_damage(trigger: &crate::TriggerDefinition) -> bool {
    trigger.event == crate::TriggerEventKind::Damage
        && trigger.additional_events.is_empty()
        && trigger.controller_scope == crate::TriggerControllerScope::Any
        && trigger.object_filter == Some(crate::TargetPredicate::Player)
        && trigger.captures.is_empty()
}

/// An unrestricted creature subject with a predicate on its counterpart.
/// Every field read by a different observation path must be absent.
fn battlefield_pair(ability: &AbilityDefinition, trigger: &crate::TriggerDefinition) -> bool {
    trigger.event == crate::TriggerEventKind::CombatBlock
        && trigger.additional_events.is_empty()
        && ability.active_zones.zones == [AbilityZone::Battlefield]
        && trigger.controller_scope == crate::TriggerControllerScope::Any
        && !trigger.exclude_source
        && trigger.step.is_none()
        && trigger.source_tap_condition == crate::SourceTapCondition::Any
        && trigger.activation_kind_filter == crate::TriggerActivationKindFilter::Any
        && trigger.activation_cost_filter == crate::TriggerActivationCostFilter::Any
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Any
        && trigger.object_filter.is_some()
        && trigger.observation_condition.is_none()
        && trigger.intervening_condition.is_none()
        && trigger.condition_program.is_none()
        && (trigger.captures.is_empty()
            || trigger.captures == [crate::TriggerCapture::BlockPairMembers])
}

fn other_player_step(ability: &AbilityDefinition, trigger: &crate::TriggerDefinition) -> bool {
    trigger.event == crate::TriggerEventKind::StepOrPhase
        && trigger.step.is_some()
        && trigger.additional_events.is_empty()
        && trigger.controller_scope == crate::TriggerControllerScope::Any
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && trigger.object_filter.is_none()
        && !trigger.exclude_source
        && !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        && trigger.captures.is_empty()
}

fn attack_declaration(ability: &AbilityDefinition, trigger: &crate::TriggerDefinition) -> bool {
    let capture_shape = (trigger.subject == crate::TriggerSubject::AttacksAttachedPlayer
        && trigger.captures == [crate::TriggerCapture::DefendingPlayer])
        || (trigger.subject == crate::TriggerSubject::AttacksAttachedOrSourcePlayer
            && trigger.captures.is_empty())
        || (trigger.subject == crate::TriggerSubject::PlayerAttacksSourceController
            && trigger.captures == [crate::TriggerCapture::AttackingPlayer]);
    trigger.event == crate::TriggerEventKind::AttackersDeclared
        && trigger.additional_events.is_empty()
        && trigger.controller_scope == crate::TriggerControllerScope::Any
        && trigger.object_filter.is_none()
        && trigger.observation_condition.is_none()
        && ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        && capture_shape
}

pub(super) fn valid_trigger_subject(
    ability: &AbilityDefinition,
    trigger: &crate::TriggerDefinition,
) -> bool {
    if trigger.subject.observes_block_pairs() {
        return battlefield_pair(ability, trigger);
    }
    if trigger.subject == crate::TriggerSubject::OtherPlayerStep {
        return other_player_step(ability, trigger);
    }
    if trigger.zone_change_reason == crate::ZoneChangeReasonFilter::WhileControllerActivatesCraft
        && !valid_craft_departure(ability, trigger)
    {
        return false;
    }
    if trigger.observes(crate::TriggerEventKind::FinishVoting) {
        return trigger.event == crate::TriggerEventKind::FinishVoting
            && trigger.additional_events.is_empty()
            && ability.active_zones.zones == [AbilityZone::Battlefield]
            && ability.targets.is_empty()
            && ability.mode_choice.is_none()
            && trigger.subject == crate::TriggerSubject::Any
            && trigger.controller_scope == crate::TriggerControllerScope::Any
            && !trigger.exclude_source
            && trigger.object_filter.is_none()
            && trigger.condition_program.is_none()
            && trigger.intervening_condition.is_none()
            && trigger.observation_condition.is_none()
            && trigger.captures.is_empty();
    }
    if trigger.observes(crate::TriggerEventKind::FinalChapterTriggered) {
        return final_chapter_subject(ability, trigger);
    }
    if SOURCE_EVENTS
        .into_iter()
        .any(|event| trigger.observes(event))
    {
        return plain_source_event(trigger) || trigger.described_subject().is_some();
    }
    if let Some(valid) = act_subject(ability, trigger) {
        return valid;
    }
    if trigger.observes(crate::TriggerEventKind::BecomesMonstrous) {
        return becomes_monstrous(ability, trigger);
    }
    if let Some(valid) = grouping_subject(ability, trigger) {
        return valid;
    }
    if trigger.subject == crate::TriggerSubject::TargetedPlayer {
        return targeted_player(trigger);
    }
    if trigger.subject == crate::TriggerSubject::EnchantedCreatureCombatDamage {
        return enchanted_combat_damage(trigger);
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
        return attack_declaration(ability, trigger);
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
            | crate::TriggerSubject::ControlledCreatureCombatDamage
    ) {
        return trigger.event == crate::TriggerEventKind::Damage
            && trigger.additional_events.is_empty()
            && trigger.controller_scope == crate::TriggerControllerScope::SourceController
            && trigger.object_filter == Some(crate::TargetPredicate::Player)
            && trigger.captures.is_empty()
            && trigger.observation_condition.is_none()
            // The engine refuses a condition program that it cannot give
            // the dealer of the hit.
            && trigger.intervening_condition.is_none()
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
            | crate::TriggerSubject::SourceAttackingAlone
    ) {
        return trigger.event == crate::TriggerEventKind::AttackersDeclared
            && trigger.additional_events.is_empty()
            && trigger.controller_scope == crate::TriggerControllerScope::Any;
    }
    // A change of control names its permanent and the player who gains it:
    // the source for anyone, or for the controller of the ability, and a
    // described permanent for an opponent.
    if trigger.event == crate::TriggerEventKind::ControllerChanged
        && trigger.from_zone == Some(AbilityZone::Battlefield)
    {
        let scope = trigger.controller_scope;
        let source = trigger.subject == crate::TriggerSubject::Source
            && trigger.object_filter.is_none()
            && matches!(
                scope,
                crate::TriggerControllerScope::Any
                    | crate::TriggerControllerScope::SourceController
            );
        let described = trigger.subject == crate::TriggerSubject::Any
            && scope == crate::TriggerControllerScope::OpponentOfSourceController
            && trigger.captures.is_empty()
            && matches!(
                trigger.object_filter,
                Some(crate::TargetPredicate::ObjectMatching {
                    domain: crate::TargetObjectDomain::Permanent,
                    ..
                })
            );
        return source || described;
    }
    plain_subject(ability, trigger)
}

/// The subjects that need no more than the event and the subject kind.
fn plain_subject(ability: &AbilityDefinition, trigger: &crate::TriggerDefinition) -> bool {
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
            ) || (matches!(
                trigger.subject,
                crate::TriggerSubject::AttachedObject | crate::TriggerSubject::AttachedAttacker
            ) && ability.traits.contains(&AbilityTrait::UsesAttachedObject))))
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
    // A condition program is tested at the declaration (rule 603.4).
    if trigger.controller_scope != crate::TriggerControllerScope::Any {
        return false;
    }
    match trigger.event {
        crate::TriggerEventKind::BecomesBlocking | crate::TriggerEventKind::BecomesBlocked => {
            (trigger.subject == crate::TriggerSubject::Source
                || trigger.described_subject().is_some()
                // "One or more creatures block" (rule 603.2c).
                || trigger.subject == crate::TriggerSubject::SimultaneousMatching
                // The declaration observes the attached creature itself,
                // blocking or becoming blocked (rules 509.3a and 509.3c).
                || (trigger.subject == crate::TriggerSubject::AttachedObject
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

// These events admit only an observation of the source itself. A condition
// program guards it at the event and at resolution (rule 603.4).
fn plain_source_event(trigger: &crate::TriggerDefinition) -> bool {
    trigger.additional_events.is_empty()
        && trigger.subject == crate::TriggerSubject::Source
        && trigger.controller_scope == crate::TriggerControllerScope::SourceController
        && trigger.object_filter.is_none()
        && trigger.observation_condition.is_none()
        && trigger.intervening_condition.is_none()
        && trigger.captures.is_empty()
}

/// The subject names the first object of the act: the source, the permanent
/// that the source is attached to, or each object that the filter describes.
fn object_act(ability: &AbilityDefinition, trigger: &crate::TriggerDefinition) -> bool {
    let subject = match trigger.subject {
        crate::TriggerSubject::Any | crate::TriggerSubject::Source => true,
        // "One or more creatures you control fight."
        crate::TriggerSubject::SimultaneousMatching => {
            trigger.event == crate::TriggerEventKind::ObjectAct(crate::ObjectAct::Fights)
                && trigger.observation_condition.is_none()
        }
        crate::TriggerSubject::AttachedObject => {
            ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        }
        _ => false,
    };
    subject
        && trigger.additional_events.is_empty()
        && trigger.captures.is_empty()
        && trigger.controller_scope == crate::TriggerControllerScope::Any
        && !trigger.exclude_source
        && matches!(
            trigger.object_filter,
            None | Some(
                crate::TargetPredicate::PermanentTypes(_)
                    | crate::TargetPredicate::ObjectMatching {
                        domain: crate::TargetObjectDomain::Permanent,
                        ..
                    }
            )
        )
        && matches!(
            trigger.observation_condition,
            None | Some(crate::TriggerObservationCondition::ActsOn(_))
        )
}

/// The source, or each permanent that a filter describes, on the battlefield
/// (rule 603.2).
fn counter_placement(trigger: &crate::TriggerDefinition) -> bool {
    // A total is a fact of the source's own counters.
    let limited = matches!(
        trigger.observation_condition,
        None | Some(
            crate::TriggerObservationCondition::OnlyOnceEachTurn
                | crate::TriggerObservationCondition::CountersBy(_)
                | crate::TriggerObservationCondition::FirstForObjectThisTurn
        )
    ) || matches!(
        trigger.observation_condition,
        Some(crate::TriggerObservationCondition::CounterTotalReaches(total))
            if total > 0 && trigger.subject == crate::TriggerSubject::Source
    );
    limited
        && trigger.additional_events.is_empty()
        && trigger.intervening_condition.is_none()
        && trigger.condition_program.is_none()
        && trigger.captures.is_empty()
        && (trigger.described_subject().is_some()
            || grouped_counters(trigger)
            || trigger.subject == crate::TriggerSubject::Source
                && trigger.controller_scope == crate::TriggerControllerScope::SourceController
                && trigger.object_filter.is_none())
}

/// One trigger for each change that puts or removes counters on one or more
/// described permanents (rule 603.2c).
fn grouped_counters(trigger: &crate::TriggerDefinition) -> bool {
    trigger.subject == crate::TriggerSubject::SimultaneousMatching
        && trigger.controller_scope == crate::TriggerControllerScope::Any
        && !trigger.exclude_source
        && matches!(
            trigger.object_filter,
            Some(crate::TargetPredicate::ObjectMatching {
                domain: crate::TargetObjectDomain::Permanent,
                ..
            })
        )
}

/// The events that admit their own subjects.
fn act_subject(ability: &AbilityDefinition, trigger: &crate::TriggerDefinition) -> Option<bool> {
    if trigger.watches_counters() {
        return Some(counter_placement(trigger));
    }
    if let crate::TriggerEventKind::ObjectAct(_) = trigger.event {
        return Some(object_act(ability, trigger));
    }
    // "This permanent's cumulative upkeep" and "this scheme": the act names
    // the source.
    let named = matches!(
        trigger.event,
        crate::TriggerEventKind::PlayerAction(
            crate::PlayerAction::PayCumulativeUpkeep
                | crate::PlayerAction::DeclineCumulativeUpkeep
                | crate::PlayerAction::SetSchemeInMotion
                | crate::PlayerAction::Planeswalk
                | crate::PlayerAction::PlaneswalkAway
        )
    );
    (named && trigger.subject == crate::TriggerSubject::Source)
        .then(|| trigger.additional_events.is_empty() && trigger.object_filter.is_none())
}

/// The subjects that say how the members of one event group.
fn grouping_subject(
    ability: &AbilityDefinition,
    trigger: &crate::TriggerDefinition,
) -> Option<bool> {
    if let crate::TriggerSubject::MatchingDamage(watch) = trigger.subject {
        // Only a created watcher has a record to compare the damage with.
        let recorded = watch.recorded == crate::DamageRecorded::Nothing
            || ability.link.is_some_and(|link| {
                link.role == crate::CREATED_WATCH_LINK_ROLE
                    || link.role == crate::SECOND_CREATED_WATCH_LINK_ROLE
            });
        return Some(recorded && valid_damage_watch(trigger, watch));
    }
    (trigger.subject == crate::TriggerSubject::SimultaneousMatching).then(|| {
        // A card in a graveyard observes a declaration of attackers too
        // (rule 113.6k). No observer there reads another group.
        (ability.active_zones.zones == [AbilityZone::Battlefield]
            || ability.active_zones.zones == [AbilityZone::Graveyard]
                && trigger.event == crate::TriggerEventKind::AttackersDeclared)
            && valid_event_group(trigger)
    })
}

/// One trigger for each simultaneous event with a described member (rule
/// 603.2c). These are the events that the engine commits as one event: a zone
/// change batch and a declaration of attackers or blockers. A permanent that leaves is read by
/// any trigger filter; a card of a graveyard needs the graveyard domain.
fn valid_event_group(trigger: &crate::TriggerDefinition) -> bool {
    let (from, to) = (trigger.from_zone, trigger.to_zone);
    let zone_change = trigger.event == crate::TriggerEventKind::ZoneChange;
    let other_zone = matches!(
        to,
        Some(
            AbilityZone::Graveyard | AbilityZone::Hand | AbilityZone::Library | AbilityZone::Exile
        )
    );
    let departure =
        zone_change && from == Some(AbilityZone::Battlefield) && (to.is_none() || other_zone);
    // Cards that leave a graveyard, or arrive from anywhere but the battlefield.
    let cards = zone_change
        && ((from == Some(AbilityZone::Graveyard) && (to.is_none() || other_zone))
            || (other_zone
                && from != to
                && matches!(
                    from,
                    None | Some(AbilityZone::Hand | AbilityZone::Library | AbilityZone::Exile)
                )))
        && trigger.controller_scope == crate::TriggerControllerScope::Any
        && matches!(
            trigger.object_filter,
            Some(crate::TargetPredicate::ObjectMatching {
                domain: crate::TargetObjectDomain::Graveyard,
                ..
            })
        );
    // A declaration of blockers is one event for each side of it.
    let blocked = matches!(
        trigger.event,
        crate::TriggerEventKind::BecomesBlocked | crate::TriggerEventKind::BecomesBlocking
    ) && from.is_none()
        && to.is_none()
        && trigger.controller_scope == crate::TriggerControllerScope::Any
        && !trigger.exclude_source
        && trigger.observation_condition.is_none()
        && matches!(
            trigger.object_filter,
            Some(crate::TargetPredicate::ObjectMatching {
                domain: crate::TargetObjectDomain::Permanent,
                ..
            })
        );
    // The losses of life of one event.
    let life = trigger.event == crate::TriggerEventKind::LifeChange
        && from.is_none()
        && to.is_none()
        && matches!(
            trigger.observation_condition,
            Some(crate::TriggerObservationCondition::LifeLostExactly(_))
        );
    // Permanents that enter, and the tokens that a player creates.
    let entry = zone_change
        && to == Some(AbilityZone::Battlefield)
        && from != Some(AbilityZone::Battlefield);
    let tokens = trigger.event
        == crate::TriggerEventKind::PlayerAction(crate::PlayerAction::CreateToken)
        && from.is_none()
        && to.is_none();
    // A discard is one event for each instruction (rule 701.9a). The filter
    // reads the card where it arrives.
    let discard = zone_change
        && from == Some(AbilityZone::Hand)
        && to.is_none()
        && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Discard
        && trigger.observation_condition.is_none()
        && matches!(
            trigger.object_filter,
            None | Some(crate::TargetPredicate::ObjectMatching {
                domain: crate::TargetObjectDomain::Graveyard,
                ..
            })
        );
    // The cards of one mill move at the same time (rule 701.17a). A
    // replacement can change the destination (701.17c).
    let milled = zone_change
        && from == Some(AbilityZone::Library)
        && to.is_none()
        && matches!(
            trigger.zone_change_reason,
            crate::ZoneChangeReasonFilter::Mill | crate::ZoneChangeReasonFilter::MillByEachPlayer
        )
        && matches!(
            trigger.object_filter,
            None | Some(crate::TargetPredicate::ObjectMatching {
                domain: crate::TargetObjectDomain::Graveyard,
                ..
            })
        );
    // A declaration of attackers or blockers (rules 508.1 and 509.1) is one
    // event for all the attackers that it names.
    let attack = trigger.event.names_attackers()
        && from.is_none()
        && to.is_none()
        && trigger.controller_scope == crate::TriggerControllerScope::Any
        && !trigger.exclude_source
        && match &trigger.observation_condition {
            None => true,
            Some(
                crate::TriggerObservationCondition::DeclaredAttackers { minimum, .. }
                | crate::TriggerObservationCondition::AttackGroup { minimum, .. },
            ) => *minimum > 0,
            Some(crate::TriggerObservationCondition::DeclaredAttackersBeside {
                others, ..
            }) => *others > 0,
            Some(_) => false,
        }
        && matches!(
            trigger.object_filter,
            Some(crate::TargetPredicate::ObjectMatching {
                domain: crate::TargetObjectDomain::Permanent,
                ..
            })
        );
    // One cost or one instruction can tap several permanents. The observer
    // of the tap reads the described subject.
    let tapped = trigger.event == crate::TriggerEventKind::PermanentTapped
        && trigger.described_subject().is_some();
    trigger.additional_events.is_empty()
        && (trigger.captures.is_empty()
            || crate::event_members::keeps(trigger)
            || attack && attack_group_capture(trigger))
        && (departure
            || cards
            || blocked
            || discard
            || milled
            || attack
            || entry
            || tokens
            || life
            || tapped)
}

/// A grouped declaration can keep the one player that it names: the attacking
/// player of any group, or the attacked player of a group by player.
fn attack_group_capture(trigger: &crate::TriggerDefinition) -> bool {
    match trigger.captures.as_slice() {
        [crate::TriggerCapture::AttackingPlayer] => true,
        [crate::TriggerCapture::DefendingPlayer] => matches!(
            trigger.observation_condition,
            Some(crate::TriggerObservationCondition::AttackGroup {
                planeswalkers: false,
                defenders: crate::AttackGroupDefenders::Each
                    | crate::AttackGroupDefenders::Opponents
                    | crate::AttackGroupDefenders::Enchanted
                    | crate::AttackGroupDefenders::Initiative,
                ..
            })
        ),
        _ => false,
    }
}

/// A damage watch keeps a condition of the event itself, or an intervening
/// "if" that reads no value of the event: the boundary tests that one for
/// each observed trigger (rule 603.4). A watch of one damaged permanent also
/// keeps a condition about that permanent, and one of one damaged player a
/// condition about that player.
pub(super) fn valid_watch_condition(
    ability: &AbilityDefinition,
    catalog: &crate::DefinitionCatalog,
) -> bool {
    ability.trigger.as_ref().is_none_or(|trigger| {
        let crate::TriggerSubject::MatchingDamage(watch) = trigger.subject else {
            return true;
        };
        trigger.condition_program.is_none_or(|id| {
            catalog.program(id).is_some_and(|program| {
                let of_damaged = watch.stores_damaged() && crate::reads_damaged_only(program)
                    || watch.stores_player()
                        && !watch.names_dealer_controller()
                        && crate::reads_event_player_only(program);
                program.kind == vizier_rules::ProgramKind::TriggerEventCondition
                    || program.kind == vizier_rules::ProgramKind::TriggerCondition
                        && (of_damaged || !crate::reads_event_values(program))
            })
        })
    })
}

/// A watch tests its sources with the object filter, which a watch of the
/// attached permanent does not need, and a damaged permanent with its
/// observation condition.
fn valid_damage_watch(trigger: &crate::TriggerDefinition, watch: crate::DamageWatch) -> bool {
    let permanent = |predicate: &crate::TargetPredicate| {
        matches!(
            predicate,
            crate::TargetPredicate::ObjectMatching {
                domain: crate::TargetObjectDomain::Permanent,
                ..
            }
        )
    };
    let amount_only = trigger.captures.is_empty() && trigger.condition_program.is_none();
    trigger.event == crate::TriggerEventKind::Damage
        && trigger.additional_events.is_empty()
        && trigger.controller_scope == crate::TriggerControllerScope::Any
        && match trigger.object_filter {
            None => true,
            Some(crate::TargetPredicate::ObjectMatching {
                domain: crate::TargetObjectDomain::Permanent,
                ..
            }) => watch.dealer != crate::DamageDealer::AttachedHost,
            Some(_) => false,
        }
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && (trigger.captures.is_empty()
            || crate::event_members::keeps(trigger) && crate::event_members::groups_dealers(watch))
        && match &trigger.observation_condition {
            None => true,
            Some(crate::TriggerObservationCondition::DamagedPermanent(predicate)) => {
                watch.permanents && permanent(predicate)
            }
            Some(crate::TriggerObservationCondition::RecipientDamageEquals(amount)) => {
                amount_only && *amount > 0 && watch.tests_each_recipient()
            }
            Some(crate::TriggerObservationCondition::DamageEqualsToughness(predicate)) => {
                amount_only && watch.tests_recipient_toughness() && permanent(predicate)
            }
            Some(_) => false,
        }
        && watch.has_recipient()
        && watch.excess_is_named()
        && (!watch.watches_excess() || trigger.object_filter.is_none())
        && (watch.recorded != crate::DamageRecorded::Recipient
            || watch.permanents && watch.players == crate::DamagedPlayers::Excluded)
        && trigger.intervening_condition.is_none()
        && !trigger.exclude_source
}

#[cfg(test)]
mod damage_amount_tests {
    use crate::{
        DamageDealer, DamageKindFilter, DamageRecorded, DamageWatch, DamageWatchGrouping,
        DamagedPlayers, SourceTapCondition, TargetPredicate, TriggerActivationCostFilter,
        TriggerActivationKindFilter, TriggerControllerScope, TriggerDefinition, TriggerEventKind,
        TriggerObservationCondition, TriggerSubject, ZoneChangeReasonFilter,
    };

    fn admits(watch: DamageWatch, condition: TriggerObservationCondition) -> bool {
        let trigger = TriggerDefinition {
            event: TriggerEventKind::Damage,
            additional_events: Vec::new(),
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            activation_cost_filter: TriggerActivationCostFilter::Any,
            activation_kind_filter: TriggerActivationKindFilter::Any,
            condition_program: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: ZoneChangeReasonFilter::Any,
            object_filter: None,
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::MatchingDamage(watch),
            captures: Vec::new(),
            observation_condition: Some(condition),
        };
        super::valid_damage_watch(&trigger, watch)
    }

    #[test]
    fn rejects_forged_damage_amount_observations() {
        use TriggerObservationCondition::{DamageEqualsToughness, RecipientDamageEquals};
        let mut watch = DamageWatch {
            grouping: DamageWatchGrouping::EachSource,
            players: DamagedPlayers::Any,
            permanents: true,
            kind: DamageKindFilter::Any,
            dealer: DamageDealer::Object,
            recorded: DamageRecorded::Nothing,
        };
        assert!(admits(watch, RecipientDamageEquals(7)));
        assert!(!admits(watch, RecipientDamageEquals(0)));
        watch.grouping = DamageWatchGrouping::EachPair;
        assert!(!admits(watch, RecipientDamageEquals(7)));
        let toughness = || DamageEqualsToughness(Box::new(TargetPredicate::Player));
        assert!(!admits(watch, toughness()));
        watch.players = DamagedPlayers::Excluded;
        assert!(!admits(watch, toughness()));
        watch.grouping = DamageWatchGrouping::EachRecipient;
        assert!(!admits(watch, toughness()));
    }
}
