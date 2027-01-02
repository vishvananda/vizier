#[path = "combat_dethrone.rs"]
pub(in crate::game) mod dethrone;

#[path = "combat_pack_tactics.rs"]
mod pack_tactics;

#[path = "combat_training.rs"]
mod training;

#[path = "combat_attacked_controller.rs"]
pub(in crate::game) mod attacked_controller;

#[path = "combat_corpus_aura.rs"]
mod corpus_aura;

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::{TriggerEventKind, TriggerSubject};
use vizier_core::{EventSeq, ObjectId, PlayerId};
use vizier_rules::ActionKind;

use super::command::{BoundaryPlan, faulted};
use super::described_subjects;
use super::triggers::ObservedTrigger;
use super::{
    EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingObjectChoiceDecision,
};
use crate::state::{
    Duration, EffectKind, EffectState, MagicEventKind, ObjectReference, ObjectRole,
    RuleQueryEffect, RuleQueryKind, RuleTag, RulesSource, TurnIdRef, TypedValue, ZoneChangeRequest,
    ZoneKind, duration_active,
};

/// Tag 55: tag 49 belongs to the Island Sanctuary attack restriction, which
/// this partition shared until 12 September 2026.
pub(super) const LABELED_DEFENDER_PARTITION: RuleTag = RuleTag(55);

#[cfg(test)]
pub(super) fn observe_attackers(
    engine: &MagicEngine,
    attackers: &[ObjectId],
    defending_player: PlayerId,
    caused_by: EventSeq,
) -> Result<Vec<ObservedTrigger>, EngineFault> {
    observe_declared_attackers(engine, attackers, defending_player, caused_by, &[])
}

/// A card in a graveyard or an emblem observes the declaration: each described
/// attacker, or all of them as one group (rules 113.6k, 114.4 and 508.1m).
fn observe_outside_attack(
    engine: &MagicEngine,
    (attackers, defending_player, assignments): (
        &[ObjectId],
        PlayerId,
        &[crate::state::AttackerAssignment],
    ),
    caused_by: EventSeq,
    observed: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    let kind = TriggerEventKind::AttackersDeclared;
    let graveyard = super::graveyard_watchers::watching(query, kind)?
        .into_iter()
        .map(|watcher| (watcher.object, watcher.controller, watcher.ability));
    let emblems = super::emblem_watchers::watching(query, kind)?
        .into_iter()
        .map(|watcher| (watcher.object, watcher.controller, watcher.ability));
    for (object, controller, ability) in graveyard.chain(emblems) {
        let each = described_subjects::Watcher::of(query, object, controller, ability);
        let declaration = (attackers, defending_player, assignments);
        if described_subjects::observe_attack(each, declaration, caused_by, observed) {
            continue;
        }
        let Some(group) = described_subjects::Watcher::of_group(query, object, controller, ability)
        else {
            continue;
        };
        if !group.observe_attack_groups(declaration, caused_by, observed)? {
            group.observe_declaration(attackers, caused_by, observed)?;
        }
    }
    Ok(())
}

pub(super) fn observe_declared_attackers(
    engine: &MagicEngine,
    attackers: &[ObjectId],
    defending_player: PlayerId,
    caused_by: EventSeq,
    assignments: &[crate::state::AttackerAssignment],
) -> Result<Vec<ObservedTrigger>, EngineFault> {
    if attackers.is_empty() {
        return Ok(Vec::new());
    }
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let mut observed = Vec::new();
    let face_up = super::triggers::step_sources::face_up_cards(engine.rules_query());
    for source in engine
        .objects_in(battlefield)
        .iter()
        .copied()
        .chain(face_up)
    {
        let Some(state) = engine.state.objects().get(source) else {
            continue;
        };
        match &state.role {
            ObjectRole::Permanent(permanent) if !permanent.phased_out => {}
            ObjectRole::ZoneCard => {}
            ObjectRole::Permanent(_)
            | ObjectRole::Spell(_)
            | ObjectRole::StackAbility(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => continue,
        }
        let Some(controller) = engine.controller(source) else {
            return Err(EngineFault::TriggerPlayer);
        };
        let mut captured_origins = BTreeSet::new();
        for ability in super::combat_trigger_definitions::definitions(
            engine,
            source,
            TriggerEventKind::AttackersDeclared,
        )? {
            let Some(trigger) = ability.trigger.as_ref() else {
                continue;
            };
            if let Some(
                vizier_content_magic::TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(
                    threshold,
                ),
            ) = trigger.observation_condition
                && super::creature_power::count(engine.rules_query(), controller, threshold)? == 0
            {
                continue;
            }
            let watcher =
                described_subjects::Watcher::of(engine.rules_query(), source, controller, ability);
            if described_subjects::observe_attack(
                watcher,
                (attackers, defending_player, assignments),
                caused_by,
                &mut observed,
            ) {
                continue;
            }
            if trigger.subject == TriggerSubject::SimultaneousMatching {
                if let Some(group) = described_subjects::Watcher::of_group(
                    engine.rules_query(),
                    source,
                    controller,
                    ability,
                ) && !group.observe_attack_groups(
                    (attackers, defending_player, assignments),
                    caused_by,
                    &mut observed,
                )? {
                    group.observe_declaration(attackers, caused_by, &mut observed)?;
                }
                continue;
            }
            if trigger.subject == TriggerSubject::AttackerAgainstController {
                observed.extend(attacked_controller::observe(
                    engine.state.active_flow_address(),
                    ability,
                    &ObjectReference::Live(source),
                    controller,
                    caused_by,
                    (attackers, defending_player, assignments),
                )?);
                continue;
            }
            if corpus_aura::handles(trigger.subject) {
                observed.extend(corpus_aura::observe(
                    engine,
                    ability,
                    source,
                    controller,
                    caused_by,
                    (attackers, defending_player, assignments),
                )?);
                continue;
            }
            if let Some(
                vizier_content_magic::TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(
                    threshold,
                ),
            ) = trigger.observation_condition
                && !pack_tactics::matches(engine, controller, attackers, threshold)?
            {
                continue;
            }
            let matches = match (trigger.controller_scope, trigger.subject) {
                (
                    vizier_content_magic::TriggerControllerScope::Any,
                    TriggerSubject::SourceAttackingMostLifePlayer,
                ) => dethrone::matches(engine, source, attackers, defending_player, assignments)?,
                (
                    vizier_content_magic::TriggerControllerScope::Any,
                    TriggerSubject::SourceWithGreaterPowerAttacker,
                ) => training::matches(engine, source, attackers)?,
                (
                    vizier_content_magic::TriggerControllerScope::Any
                    | vizier_content_magic::TriggerControllerScope::SourceController,
                    TriggerSubject::Source,
                ) => attackers.contains(&source),
                (
                    vizier_content_magic::TriggerControllerScope::Any,
                    TriggerSubject::SourceAttackingAlone,
                ) => attackers.len() == 1 && attackers.contains(&source),
                (
                    vizier_content_magic::TriggerControllerScope::Any,
                    TriggerSubject::SourceWithTwoOtherAttackers,
                ) => attackers.len() >= 3 && attackers.contains(&source),
                (
                    vizier_content_magic::TriggerControllerScope::SourceController,
                    TriggerSubject::LoneAttacker,
                ) => attackers.len() == 1 && engine.controller(attackers[0]) == Some(controller),
                (vizier_content_magic::TriggerControllerScope::Any, TriggerSubject::Any) => true,
                (
                    vizier_content_magic::TriggerControllerScope::SourceController,
                    TriggerSubject::Any,
                ) => attackers
                    .iter()
                    .any(|attacker| engine.controller(*attacker) == Some(controller)),
                _ => false,
            };
            if !matches
                || !attack_observation_holds(
                    engine.rules_query(),
                    source,
                    trigger.observation_condition.as_ref(),
                )?
            {
                continue;
            }
            if super::token_attachment_counters::owns(engine, ability) {
                if captured_origins.insert(ability.id) {
                    observed.extend(super::token_attachment_counters::observe(
                        engine, ability, source, controller, caused_by,
                    )?);
                }
                continue;
            }
            let mut captured = trigger
                .captures
                .iter()
                .map(|capture| match capture {
                    vizier_content_magic::TriggerCapture::DefendingPlayer => {
                        let attacker = if trigger.subject == TriggerSubject::LoneAttacker {
                            attackers[0]
                        } else {
                            source
                        };
                        Ok(TypedValue::Player(
                            assignments
                                .iter()
                                .find(|assignment| assignment.attacker == attacker)
                                .map_or(defending_player, |assignment| assignment.defending_player),
                        ))
                    }
                    // Every declared attacker has one controller (rule 508.1).
                    vizier_content_magic::TriggerCapture::AttackingPlayer => attackers
                        .first()
                        .and_then(|attacker| engine.controller(*attacker))
                        .map(TypedValue::Player)
                        .ok_or(EngineFault::TriggerPlayer),
                    vizier_content_magic::TriggerCapture::ActivePlayerUntappedLandsAtTurnStart
                    | vizier_content_magic::TriggerCapture::DamagedBySourceThisTurnDied
                    | vizier_content_magic::TriggerCapture::LifeLost
                    | vizier_content_magic::TriggerCapture::LifeGained
                    | vizier_content_magic::TriggerCapture::EnlistedCreature
                    | vizier_content_magic::TriggerCapture::ActivatedStackAbility
                    | vizier_content_magic::TriggerCapture::ActivatedObject
                    | vizier_content_magic::TriggerCapture::SourceZoneChangeSuccessor
                    | vizier_content_magic::TriggerCapture::ZoneChangeSuccessor
                    | vizier_content_magic::TriggerCapture::ZoneChangePredecessor
                    | vizier_content_magic::TriggerCapture::GiftRecipient
                    | vizier_content_magic::TriggerCapture::ExploitedBySource
                    | vizier_content_magic::TriggerCapture::ConspirePaid
                    | vizier_content_magic::TriggerCapture::ReplicatePayments(_)
                    | vizier_content_magic::TriggerCapture::SquadPayments(_)
                    | vizier_content_magic::TriggerCapture::TimesKicked
                    | vizier_content_magic::TriggerCapture::PaidCounterAmount
                    | vizier_content_magic::TriggerCapture::SourceCastFromHand
                    | vizier_content_magic::TriggerCapture::PriorSpellsCastThisTurn
                    | vizier_content_magic::TriggerCapture::PriorQualifiedCasts(_)
                    | vizier_content_magic::TriggerCapture::SpellManaSpent
                    | vizier_content_magic::TriggerCapture::SpellColorsSpent
                    | vizier_content_magic::TriggerCapture::SpellColoredManaSpent
                    | vizier_content_magic::TriggerCapture::DamageRecipientObject
                    | vizier_content_magic::TriggerCapture::StepAttachedObject
                    | vizier_content_magic::TriggerCapture::BattlefieldEntryActor
                    | vizier_content_magic::TriggerCapture::DrawingPlayer
                    | vizier_content_magic::TriggerCapture::BattlefieldEntryController
                    | vizier_content_magic::TriggerCapture::DiscardCauseController
                    | vizier_content_magic::TriggerCapture::DiscardingPlayer
                    | vizier_content_magic::TriggerCapture::SpellCaster
                    | vizier_content_magic::TriggerCapture::EventMembers
                    | vizier_content_magic::TriggerCapture::BlockPairMembers => {
                        Err(EngineFault::TriggerConditionProgramUnhandled)
                    }
                })
                .collect::<Result<Vec<_>, _>>()?;
            if trigger.subject == TriggerSubject::LoneAttacker {
                captured.insert(0, TypedValue::Object(ObjectReference::Live(attackers[0])));
            }
            if vizier_content_magic::destroys_nonattackers_from_observed_group(
                engine.pack.catalog(),
                ability,
            ) {
                let attacking_player = engine
                    .controller(attackers[0])
                    .ok_or(EngineFault::TriggerPlayer)?;
                captured.push(TypedValue::Player(attacking_player));
                captured.extend(
                    attackers
                        .iter()
                        .copied()
                        .map(|attacker| TypedValue::Object(ObjectReference::Live(attacker))),
                );
            }
            observed.push(ObservedTrigger {
                address: engine.state.active_flow_address(),
                ability: ability.clone(),
                source: ObjectReference::Live(source),
                controller,
                caused_by,
                captured,
            });
        }
    }
    super::granted_grantor::bind(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        &mut observed,
    )?;
    super::ring::observe_attack(engine, attackers, caused_by, &mut observed)?;
    described_subjects::observe_created_attack(
        engine.rules_query(),
        (attackers, defending_player, assignments),
        caused_by,
        &mut observed,
    )?;
    super::trigger_condition::retain_intervening_triggers(
        &engine.state,
        engine.query_environment(),
        &mut observed,
    )?;
    let queries = engine.query_environment();
    super::trigger_condition::event::retain(&engine.state, queries, &mut observed, 0)?;
    for attacker in attackers {
        super::combat_attached_triggers::observe_declaration(
            engine,
            *attacker,
            (TriggerEventKind::AttackersDeclared, &[]),
            caused_by,
            &mut observed,
        )?;
    }

    observe_outside_attack(
        engine,
        (attackers, defending_player, assignments),
        caused_by,
        &mut observed,
    )?;
    Ok(observed)
}

#[cfg(test)]
#[path = "combat_battle_cry_tests.rs"]
pub(super) mod battle_cry_tests;

#[cfg(test)]
#[path = "combat_battalion_tests.rs"]
pub(super) mod battalion_tests;

#[cfg(test)]
#[path = "combat_exalted_tests.rs"]
pub(super) mod exalted_tests;

#[cfg(test)]
#[path = "combat_partition_tests.rs"]
pub(super) mod tests;

pub(super) fn observe_unblocked_attackers(
    engine: &MagicEngine,
    combat: &crate::state::CombatState,
    caused_by: EventSeq,
) -> Result<Vec<ObservedTrigger>, EngineFault> {
    let mut observed = Vec::new();
    for attacker in &combat.attackers {
        if attacker.block_status != crate::state::BlockStatus::Unblocked {
            continue;
        }
        let source = attacker.attacker;
        let Some(controller) = engine.controller(source) else {
            return Err(EngineFault::TriggerPlayer);
        };
        for ability in super::combat_partition_unblocked_triggers::definitions(engine, source)? {
            let Some(trigger) = ability.trigger.as_ref() else {
                continue;
            };
            if trigger.subject != TriggerSubject::Source {
                continue;
            }
            let captured = trigger
                .captures
                .iter()
                .map(|capture| match capture {
                    vizier_content_magic::TriggerCapture::DefendingPlayer => {
                        Ok(TypedValue::Player(attacker.defending_player))
                    }
                    vizier_content_magic::TriggerCapture::ActivePlayerUntappedLandsAtTurnStart
                    | vizier_content_magic::TriggerCapture::DamagedBySourceThisTurnDied
                    | vizier_content_magic::TriggerCapture::LifeLost
                    | vizier_content_magic::TriggerCapture::LifeGained
                    | vizier_content_magic::TriggerCapture::EnlistedCreature
                    | vizier_content_magic::TriggerCapture::ActivatedStackAbility
                    | vizier_content_magic::TriggerCapture::ActivatedObject
                    | vizier_content_magic::TriggerCapture::SourceZoneChangeSuccessor
                    | vizier_content_magic::TriggerCapture::ZoneChangeSuccessor
                    | vizier_content_magic::TriggerCapture::ZoneChangePredecessor
                    | vizier_content_magic::TriggerCapture::GiftRecipient
                    | vizier_content_magic::TriggerCapture::ExploitedBySource
                    | vizier_content_magic::TriggerCapture::ConspirePaid
                    | vizier_content_magic::TriggerCapture::ReplicatePayments(_)
                    | vizier_content_magic::TriggerCapture::SquadPayments(_)
                    | vizier_content_magic::TriggerCapture::TimesKicked
                    | vizier_content_magic::TriggerCapture::PaidCounterAmount
                    | vizier_content_magic::TriggerCapture::SourceCastFromHand
                    | vizier_content_magic::TriggerCapture::PriorSpellsCastThisTurn
                    | vizier_content_magic::TriggerCapture::PriorQualifiedCasts(_)
                    | vizier_content_magic::TriggerCapture::SpellManaSpent
                    | vizier_content_magic::TriggerCapture::SpellColorsSpent
                    | vizier_content_magic::TriggerCapture::SpellColoredManaSpent
                    | vizier_content_magic::TriggerCapture::DamageRecipientObject
                    | vizier_content_magic::TriggerCapture::StepAttachedObject
                    | vizier_content_magic::TriggerCapture::BattlefieldEntryActor
                    | vizier_content_magic::TriggerCapture::DrawingPlayer
                    | vizier_content_magic::TriggerCapture::BattlefieldEntryController
                    | vizier_content_magic::TriggerCapture::DiscardCauseController
                    | vizier_content_magic::TriggerCapture::DiscardingPlayer
                    | vizier_content_magic::TriggerCapture::SpellCaster
                    | vizier_content_magic::TriggerCapture::AttackingPlayer
                    | vizier_content_magic::TriggerCapture::EventMembers
                    | vizier_content_magic::TriggerCapture::BlockPairMembers => {
                        Err(EngineFault::TriggerConditionProgramUnhandled)
                    }
                })
                .collect::<Result<Vec<_>, _>>()?;
            observed.push(ObservedTrigger {
                address: engine.state.active_flow_address(),
                ability: ability.clone(),
                source: ObjectReference::Live(source),
                controller,
                caused_by,
                captured,
            });
        }
    }
    described_subjects::observe_unblocked(engine, combat, caused_by, &mut observed)?;
    // "Attacks a player and isn't blocked" reads the attack of the event.
    super::trigger_condition::event::retain(
        &engine.state,
        engine.query_environment(),
        &mut observed,
        0,
    )?;
    observed.extend(attached_unblocked_triggers(engine, combat, caused_by)?);
    observed.extend(observe_delayed_unblocked_attackers(
        engine, combat, caused_by,
    )?);
    Ok(observed)
}

/// Delayed abilities a resolved spell armed against this combat's unblocked
/// attackers. The spell remains the ability's source, and each observation
/// captures the attacker it saw.
fn observe_delayed_unblocked_attackers(
    engine: &MagicEngine,
    combat: &crate::state::CombatState,
    caused_by: EventSeq,
) -> Result<Vec<ObservedTrigger>, EngineFault> {
    let query = engine.rules_query();
    let mut observed = Vec::new();
    for (_, effect) in query.effects() {
        let crate::state::EffectKind::DelayedTrigger(delayed) = &effect.kind else {
            continue;
        };
        if delayed.event_kind != super::schedule::ATTACKER_UNBLOCKED_TRIGGER
            || effect.flow.is_some_and(|flow| flow != query.address().flow)
            || !query.duration_active(&effect.duration)
        {
            continue;
        }
        let controller = effect.controller.ok_or(EngineFault::TriggerPlayer)?;
        let ability = engine
            .pack
            .catalog()
            .ability(delayed.ability)
            .ok_or(EngineFault::AbilityDefinition)?;
        let trigger = ability
            .trigger
            .as_ref()
            .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
        if trigger.event != TriggerEventKind::AttackerUnblocked
            || trigger.subject != TriggerSubject::CombatAttacker
        {
            return Err(EngineFault::AbilityDefinition);
        }
        let crate::state::RulesSource::Object(source) = &effect.source else {
            return Err(EngineFault::UnsupportedTriggerEffect);
        };
        let watched_attacker = effect.captured.iter().find_map(|value| match value {
            TypedValue::Object(ObjectReference::Live(object)) => Some(*object),
            _ => None,
        });
        // "A creature you control" observes only its controller's attackers;
        // "a creature" observes every player's.
        let own_attackers_only = match trigger.controller_scope {
            vizier_content_magic::TriggerControllerScope::Any => false,
            vizier_content_magic::TriggerControllerScope::SourceController => true,
            _ => return Err(EngineFault::AbilityDefinition),
        };
        for attacker in &combat.attackers {
            if attacker.block_status != crate::state::BlockStatus::Unblocked
                || !engine.is_current_creature(attacker.attacker)
                || watched_attacker.is_some_and(|target| target != attacker.attacker)
                || (watched_attacker.is_none()
                    && own_attackers_only
                    && engine.controller(attacker.attacker) != Some(controller))
            {
                continue;
            }
            let mut captured = vec![TypedValue::Object(ObjectReference::Live(attacker.attacker))];
            if let Some(target) = watched_attacker {
                captured.push(TypedValue::Object(ObjectReference::Live(target)));
            }
            observed.push(ObservedTrigger {
                address: engine.state.active_flow_address(),
                ability: ability.clone(),
                source: source.clone(),
                controller,
                caused_by,
                captured,
            });
        }
    }
    Ok(observed)
}

/// Triggers on permanents attached to an unblocked attacker. Each capture
/// names the player that attacker is attacking, not one shared defender.
pub(super) fn captured_unblocked_attachment<'a>(
    engine: &MagicEngine,
    ability: &'a crate::state::StackAbilityState,
) -> Option<&'a ObjectReference> {
    let definition = engine.pack.catalog().ability(ability.definition)?;
    if !vizier_content_magic::attached_combat_power_damage_program::observes_attached_attacker(
        definition,
    ) {
        return None;
    }
    let [TypedValue::Player(_), TypedValue::Object(attacker)] = ability.captured.as_slice() else {
        return None;
    };
    Some(attacker)
}

fn attached_unblocked_triggers(
    engine: &MagicEngine,
    combat: &crate::state::CombatState,
    caused_by: EventSeq,
) -> Result<Vec<ObservedTrigger>, EngineFault> {
    let unblocked = combat
        .attackers
        .iter()
        .filter(|attacker| attacker.block_status == crate::state::BlockStatus::Unblocked)
        .map(|attacker| (attacker.attacker, attacker.defending_player))
        .collect::<BTreeMap<_, _>>();
    if unblocked.is_empty() {
        return Ok(Vec::new());
    }
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let mut observed = Vec::new();
    for source in engine.objects_in(battlefield) {
        let Some(ObjectRole::Permanent(permanent)) = engine
            .state
            .objects()
            .get(*source)
            .map(|object| &object.role)
        else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let Some((attacker, defender)) = super::query::attached_object(engine, *source)
            .filter(|attached| attached != source)
            .and_then(|attached| {
                unblocked
                    .get(&attached)
                    .map(|defender| (attached, *defender))
            })
        else {
            continue;
        };
        let Some(controller) = engine.controller(*source) else {
            return Err(EngineFault::TriggerPlayer);
        };
        for ability in super::combat_partition_unblocked_triggers::definitions(engine, *source)? {
            if ability
                .trigger
                .as_ref()
                .is_none_or(|trigger| trigger.subject != TriggerSubject::AttachedObject)
            {
                continue;
            }
            let mut captured = vec![TypedValue::Player(defender)];
            if ability
                .programs
                .resolution
                .and_then(|id| engine.pack.catalog().program(id))
                .is_some_and(|program| {
                    vizier_content_magic::unblocked_assignment_and_discard::is_program(program)
                        || (vizier_content_magic::attached_combat_power_damage_program::observes_attached_attacker(ability)
                            && vizier_content_magic::attached_combat_power_damage_program::decode(program).is_some())
                })
            {
                captured.push(TypedValue::Object(ObjectReference::Live(attacker)));
            }
            observed.push(ObservedTrigger {
                address: engine.state.active_flow_address(),
                ability: ability.clone(),
                source: ObjectReference::Live(*source),
                controller,
                caused_by,
                captured,
            });
        }
    }
    Ok(observed)
}

pub(super) fn is_ability(engine: &MagicEngine, ability: &crate::state::StackAbilityState) -> bool {
    engine
        .pack
        .catalog()
        .program(ability.program)
        .is_some_and(|program| {
            super::program_action::contains(
                &program.operations,
                ActionKind::PartitionDefendersAndRestrictBlocks,
            )
        })
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    ability: &crate::state::StackAbilityState,
) -> MagicOutcome {
    let Some((player, candidates)) = current_choice(engine, stack_object, &[]) else {
        return finish(engine, meta, stack_object, ability, &[]);
    };
    suspend(engine, meta, stack_object, player, candidates)
}

pub(super) fn current_candidates(
    engine: &MagicEngine,
    stack_object: ObjectId,
    chosen: &[ObjectId],
) -> Option<Vec<ObjectId>> {
    current_choice(engine, stack_object, chosen).map(|value| value.1)
}

pub(super) fn decision_player(
    engine: &MagicEngine,
    stack_object: ObjectId,
    chosen: &[ObjectId],
) -> Option<PlayerId> {
    current_choice(engine, stack_object, chosen).map(|value| value.0)
}

pub(super) fn choosing_attackers(
    engine: &MagicEngine,
    stack_object: ObjectId,
    chosen: &[ObjectId],
) -> bool {
    let Some(combat) = engine.active_flow().combat.as_ref() else {
        return false;
    };
    let defenders = engine
        .players_in_apnap_order()
        .into_iter()
        .filter(|player| combat.defending_players.contains(player))
        .count();
    defenders > 0
        && chosen
            .iter()
            .filter(|object| **object == stack_object)
            .count()
            == defenders
}

fn current_choice(
    engine: &MagicEngine,
    stack_object: ObjectId,
    chosen: &[ObjectId],
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let ability = engine
        .state
        .objects()
        .get(stack_object)
        .and_then(|state| match &state.role {
            ObjectRole::StackAbility(ability) if is_ability(engine, ability) => Some(ability),
            _ => None,
        })?;
    let combat = engine.active_flow().combat.as_ref()?;
    let separators = chosen
        .iter()
        .filter(|object| **object == stack_object)
        .count();
    let defenders: Vec<_> = engine
        .players_in_apnap_order()
        .into_iter()
        .filter(|player| combat.defending_players.contains(player))
        .collect();
    if separators > defenders.len() {
        return None;
    }
    let already = chosen.iter().copied().collect::<BTreeSet<_>>();
    if let Some(defender) = defenders.get(separators).copied() {
        let candidates = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .filter(|object| !already.contains(object))
            .filter(|object| engine.controller(*object) == Some(defender))
            .filter(|object| active_creature(engine, *object))
            .filter(|object| !engine.object_has_keyword(*object, "Flying"))
            .collect();
        Some((defender, candidates))
    } else {
        let candidates = combat
            .attackers
            .iter()
            .filter(|attacker| attacker.controller == ability.controller)
            .map(|attacker| attacker.attacker)
            .filter(|object| !already.contains(object))
            .collect();
        Some((ability.controller, candidates))
    }
}

pub(super) fn finish_choice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    selected: Option<ObjectId>,
    chosen: &[ObjectId],
    in_flight: &mut super::in_flight::InFlightAction,
) -> MagicOutcome {
    let mut next = chosen.to_vec();
    next.push(selected.unwrap_or(stack_object));
    if let Some((player, candidates)) = current_choice(engine, stack_object, &next) {
        if let Err(error) =
            in_flight.continue_ability_object_choice(stack_object, player, candidates.clone(), next)
        {
            return faulted(error);
        }
        return pending(engine, in_flight, stack_object, player, candidates);
    }
    let Some(ability) =
        engine
            .state
            .objects()
            .get(stack_object)
            .and_then(|state| match &state.role {
                ObjectRole::StackAbility(ability) => Some(ability.as_ref().clone()),
                _ => None,
            })
    else {
        return faulted(EngineFault::StackObject);
    };
    finish(engine, meta, stack_object, &ability, &next)
}

fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    player: PlayerId,
    candidates: Vec<ObjectId>,
) -> MagicOutcome {
    let in_flight = match super::in_flight::InFlightAction::for_resolution_object_choice(
        &engine.state,
        meta,
        stack_object,
        player,
        candidates.clone(),
    ) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let outcome = pending(engine, &in_flight, stack_object, player, candidates);
    engine.in_flight = Some(in_flight);
    outcome
}

fn pending(
    engine: &MagicEngine,
    in_flight: &super::in_flight::InFlightAction,
    source: ObjectId,
    player: PlayerId,
    candidates: Vec<ObjectId>,
) -> MagicOutcome {
    MagicOutcome::SuspendedObjectChoice(PendingObjectChoiceDecision {
        id: in_flight.decision,
        player,
        authority: engine
            .decision_authority(player)
            .expect("validated defender-partition decision player"),
        source,
        expected_revision: in_flight.decision_revision,
        candidates,
    })
}

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    ability: &crate::state::StackAbilityState,
    chosen: &[ObjectId],
) -> MagicOutcome {
    let Some(combat) = engine.active_flow().combat.as_ref() else {
        return faulted(EngineFault::CombatMissing);
    };
    let defender_count = engine
        .players_in_apnap_order()
        .into_iter()
        .filter(|player| combat.defending_players.contains(player))
        .count();
    if defender_count == 0 {
        return faulted(EngineFault::CombatHasNoDefender);
    }
    let separators: Vec<_> = chosen
        .iter()
        .enumerate()
        .filter_map(|(index, object)| (*object == stack_object).then_some(index))
        .collect();
    if separators.len() != defender_count + 1 {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let separator = separators[defender_count - 1];
    let left_blockers = chosen[..separator].iter().copied().collect::<BTreeSet<_>>();
    let left_attackers = chosen[separator + 1..separators[defender_count]]
        .iter()
        .copied()
        .collect::<BTreeSet<_>>();
    let blockers = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            engine
                .controller(*object)
                .is_some_and(|player| combat.defending_players.contains(&player))
        })
        .filter(|object| active_creature(engine, *object))
        .filter(|object| !engine.object_has_keyword(*object, "Flying"));
    let attackers = combat
        .attackers
        .iter()
        .filter(|attacker| attacker.controller == ability.controller)
        .map(|attacker| attacker.attacker);
    let mut captured = Vec::new();
    for object in blockers.chain(attackers) {
        let left = left_blockers.contains(&object) || left_attackers.contains(&object);
        captured.push(TypedValue::Object(ObjectReference::Live(object)));
        captured.push(TypedValue::Bool(left));
    }
    let Ok(mut ids) = engine
        .state
        .effects()
        .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
    else {
        return faulted(EngineFault::EffectIdentity);
    };
    let effect = EffectState {
        id: ids.remove(0),
        game: engine.state.active_game_id(),
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(ObjectReference::Live(stack_object)),
        controller: Some(ability.controller),
        created_at: engine.state.next_timestamp,
        duration: Duration::UntilEndOfCombat(TurnIdRef {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program: ability.program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Restriction,
            query: LABELED_DEFENDER_PARTITION,
            predicate: None,
            priority: 0,
        }),
        captured,
    };
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(stack_object)),
        BoundaryPlan {
            lifelink: None,
            reveal_grants: Vec::new(),
            payment_prefix: Vec::new(),
            before: vec![
                super::resolve::start_resolving(engine, stack_object),
                MagicEventKind::EffectCreated(Box::new(effect)),
            ],
            before_zone_change_batches: Vec::new(),
            middle: Vec::new(),
            middle_zone_change_batches: Vec::new(),
            post_middle: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
            ordered_draws: Vec::new(),
            draws: Vec::new(),
            random_discards: Vec::new(),
            zone_change_batches: vec![vec![ZoneChangeRequest::retire(stack_object)]],
            post_zone_change_library_edits: Vec::new(),
            after: vec![super::resolve::stop_resolving(engine, stack_object)],
            mana_activations: Vec::new(),
        },
        engine.priority_starter(),
    )
}

impl MagicEngine {
    /// Labels assigned to a permanent by resolving combat partition effects.
    #[must_use]
    pub fn audit_blocking_partitions(
        &self,
        object: ObjectId,
    ) -> Vec<(bool, Option<vizier_content_magic::CardDefId>)> {
        let attacking = self.active_flow().combat.as_ref().is_some_and(|combat| {
            combat
                .attackers
                .iter()
                .any(|attacker| attacker.attacker == object)
        });
        let query = self.rules_query();
        self.state
            .active_effects()
            .filter_map(|(_, effect)| {
                if !is_active_blocking_partition(self, effect) {
                    return None;
                }
                let left = partition_label(effect, object)?;
                let source = if attacking {
                    blocking_partition_source(query, &effect.source)
                } else {
                    None
                };
                Some((left, source))
            })
            .collect()
    }
}

fn blocking_partition_source(
    query: super::query::RulesQuery<'_>,
    source: &RulesSource,
) -> Option<vizier_content_magic::CardDefId> {
    let RulesSource::Object(source) = source else {
        return None;
    };
    let ObjectRole::StackAbility(ability) = &query.reference_object(source)?.role else {
        return None;
    };
    query
        .reference_object(&ability.source)?
        .representation
        .card_like()?
        .card_definition()
}

fn is_active_blocking_partition(engine: &MagicEngine, effect: &EffectState) -> bool {
    matches!(
        effect.kind,
        EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Restriction,
            query: LABELED_DEFENDER_PARTITION,
            ..
        })
    ) && duration_active(&engine.state, &effect.duration)
}

fn partition_label(effect: &EffectState, object: ObjectId) -> Option<bool> {
    let (pairs, _) = effect.captured.as_chunks::<2>();
    pairs.iter().find_map(|pair| match pair {
        [
            TypedValue::Object(ObjectReference::Live(captured)),
            TypedValue::Bool(left),
        ] if *captured == object => Some(*left),
        _ => None,
    })
}

pub(in crate::game) fn allows_block(
    engine: &MagicEngine,
    blocker: ObjectId,
    attacker: ObjectId,
) -> bool {
    engine.state.active_effects().all(|(_, effect)| {
        if !is_active_blocking_partition(engine, effect) {
            return true;
        }
        if engine.object_has_keyword(blocker, "Flying") {
            return true;
        }
        let label = |object| partition_label(effect, object);
        match (label(blocker), label(attacker)) {
            (_, None) => true,
            (Some(blocker), Some(attacker)) => blocker == attacker,
            (None, Some(_)) => false,
        }
    })
}

fn active_creature(engine: &MagicEngine, object: ObjectId) -> bool {
    matches!(
        engine.state.objects().get(object).map(|object| &object.role),
        Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out
    ) && engine.is_current_creature(object)
}
pub(super) fn attack_observation_holds(
    query: super::query::RulesQuery<'_>,
    source: ObjectId,
    condition: Option<&vizier_content_magic::TriggerObservationCondition>,
) -> Result<bool, EngineFault> {
    Ok(match condition {
        None
        | Some(
            vizier_content_magic::TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(_)
            | vizier_content_magic::TriggerObservationCondition::OnlyOnceEachTurn
            // The declaration observer reads the attacks before it.
            | vizier_content_magic::TriggerObservationCondition::FirstAttackThisTurn
            | vizier_content_magic::TriggerObservationCondition::FirstForObjectThisTurn,
        ) => true,
        Some(vizier_content_magic::TriggerObservationCondition::SourceSaddled) => {
            super::saddle::is_saddled(query, source)
        }
        Some(
            vizier_content_magic::TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(
                threshold,
            ),
        ) => {
            let controller = query.controller(source).ok_or(EngineFault::TriggerPlayer)?;
            super::creature_power::count(query, controller, *threshold)? > 0
        }
        Some(
            vizier_content_magic::TriggerObservationCondition::HauntedCreatureDies
            | vizier_content_magic::TriggerObservationCondition::SpellNameInCasterGraveyard
            | vizier_content_magic::TriggerObservationCondition::FromSourceControllersZone
            | vizier_content_magic::TriggerObservationCondition::ToSourceControllersZone
            | vizier_content_magic::TriggerObservationCondition::PermanentSet(_)
            | vizier_content_magic::TriggerObservationCondition::SpellCastOutsideHand
            | vizier_content_magic::TriggerObservationCondition::SpellCastFromHand
            | vizier_content_magic::TriggerObservationCondition::SpellManaValueParity { .. }
            | vizier_content_magic::TriggerObservationCondition::SpellManaValueAtMost(_)
            | vizier_content_magic::TriggerObservationCondition::SpellManaValueAtLeast(_)
            | vizier_content_magic::TriggerObservationCondition::SpellCardProperty(_)
            | vizier_content_magic::TriggerObservationCondition::DrawOrdinal(_)
            | vizier_content_magic::TriggerObservationCondition::ExceptFirstDrawOfDrawStep
            | vizier_content_magic::TriggerObservationCondition::ManaSpentReaches(_)
            | vizier_content_magic::TriggerObservationCondition::CounterTotalReaches(_)
            | vizier_content_magic::TriggerObservationCondition::LifeLostExactly(_)
            | vizier_content_magic::TriggerObservationCondition::LeavesWithoutDying
            | vizier_content_magic::TriggerObservationCondition::OriginNotBattlefield
            | vizier_content_magic::TriggerObservationCondition::CausedByOpponent
            | vizier_content_magic::TriggerObservationCondition::CausedByOpponentToOwnZone
            | vizier_content_magic::TriggerObservationCondition::CountersBy(_)
            | vizier_content_magic::TriggerObservationCondition::Exploited
            | vizier_content_magic::TriggerObservationCondition::NotDeclaredAsAttacker
            | vizier_content_magic::TriggerObservationCondition::FriendlyTargetOrdinal(_)
            | vizier_content_magic::TriggerObservationCondition::SpellTargetsPermanentTypes(_)
            | vizier_content_magic::TriggerObservationCondition::SpellCastOrdinal(_)
            | vizier_content_magic::TriggerObservationCondition::TurnSpellOrdinal { .. }
            | vizier_content_magic::TriggerObservationCondition::QualifiedSpellCastOrdinal { .. }
            | vizier_content_magic::TriggerObservationCondition::SourceHasKeyword(_)
            | vizier_content_magic::TriggerObservationCondition::CardPlayed
            | vizier_content_magic::TriggerObservationCondition::CardPlayedFromExile
            | vizier_content_magic::TriggerObservationCondition::CardPlayedOutsideHand
            // The group observer reads the count.
            | vizier_content_magic::TriggerObservationCondition::DeclaredAttackers { .. }
            | vizier_content_magic::TriggerObservationCondition::DeclaredAttackersBeside { .. }
            | vizier_content_magic::TriggerObservationCondition::AttackGroup { .. }
            | vizier_content_magic::TriggerObservationCondition::ActsOn(_)
            | vizier_content_magic::TriggerObservationCondition::DamagedPermanent(_)
            | vizier_content_magic::TriggerObservationCondition::RecipientDamageEquals(_)
            | vizier_content_magic::TriggerObservationCondition::DamageEqualsToughness(_)
            | vizier_content_magic::TriggerObservationCondition::StackCause { .. },
        ) => false,
    })
}
