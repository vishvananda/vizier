#[path = "combat_role_capture.rs"]
pub(super) mod combat_role_capture;

use super::combat_pair_triggers::{CombatPairObservation, observe_pair};
use std::collections::BTreeMap;
use vizier_content_magic::{TriggerEventKind, TriggerSubject};

use crate::state::RulesSource;
use vizier_core::{EventSeq, ObjectId};

use super::{EngineFault, MagicEngine};
use crate::state::{CombatState, EffectKind, ObjectReference, TypedValue};

pub(super) fn combat_block_triggers(
    engine: &MagicEngine,
    combat: &CombatState,
    caused_by: EventSeq,
) -> Result<Vec<super::triggers::ObservedTrigger>, EngineFault> {
    let mut observed = Vec::new();
    let declared = combat
        .blockers
        .iter()
        .filter(|blocker| blocker.origin != crate::state::BlockOrigin::PutBlocking)
        .map(|blocker| blocker.blocker)
        .collect::<Vec<_>>();
    super::described_subjects::observe_blocks(engine, combat, &declared, caused_by, &mut observed)?;
    super::combat_pair_triggers::observe_pairs(
        engine,
        combat,
        &combat
            .blockers
            .iter()
            // A creature put onto the battlefield blocking was observed on entry.
            .filter(|entry| entry.origin != crate::state::BlockOrigin::PutBlocking)
            .flat_map(|entry| {
                entry
                    .attackers
                    .iter()
                    .map(move |&attacker| (attacker, entry.blocker, entry.origin))
            }),
        caused_by,
        &mut observed,
    )?;
    // Declarations group each blocker once. Collect the reverse direction
    // while observing pairs, keeping the declaration order for predicates.
    let mut blocked_by = BTreeMap::<ObjectId, Vec<ObjectId>>::new();
    for blocker in &combat.blockers {
        if blocker.origin != crate::state::BlockOrigin::PutBlocking {
            observed.extend(declaration_triggers(
                engine,
                combat,
                blocker.blocker,
                TriggerEventKind::BecomesBlocking,
                &blocker.attackers,
                caused_by,
            )?);
        }
        for attacker in &blocker.attackers {
            blocked_by
                .entry(*attacker)
                .or_default()
                .push(blocker.blocker);
            observe_pair(
                engine,
                *attacker,
                blocker.blocker,
                CombatPairObservation {
                    role: TriggerSubject::CombatAttacker,
                    origin: blocker.origin,
                },
                caused_by,
                &mut observed,
            )?;
            observe_pair(
                engine,
                blocker.blocker,
                *attacker,
                CombatPairObservation {
                    role: TriggerSubject::CombatBlocker,
                    origin: blocker.origin,
                },
                caused_by,
                &mut observed,
            )?;
        }
    }
    for attacker in &combat.attackers {
        let blockers = blocked_by
            .get(&attacker.attacker)
            .map_or(&[][..], Vec::as_slice);
        if attacker.block_status == (crate::state::BlockStatus::BecameBlocked { event: caused_by })
            || !blockers.is_empty()
        {
            observed.extend(declaration_triggers(
                engine,
                combat,
                attacker.attacker,
                TriggerEventKind::BecomesBlocked,
                blockers,
                caused_by,
            )?);
        }
    }
    observed.extend(delayed_combat_block_triggers(
        engine, combat, caused_by, false,
    )?);
    Ok(observed)
}

fn delayed_combat_block_triggers(
    engine: &MagicEngine,
    combat: &CombatState,
    caused_by: EventSeq,
    pair_only: bool,
) -> Result<Vec<super::triggers::ObservedTrigger>, EngineFault> {
    let query = engine.rules_query();
    let mut observed = Vec::new();
    for (_, effect) in query.effects() {
        let EffectKind::DelayedTrigger(delayed) = &effect.kind else {
            continue;
        };
        if delayed.event_kind != super::schedule::CATALOG_COMBAT_BLOCK_SCHEDULE
            || effect.flow.is_some_and(|flow| flow != query.address().flow)
            || !query.duration_active(&effect.duration)
        {
            continue;
        }
        let ability = query
            .pack
            .catalog()
            .ability(delayed.ability)
            .ok_or(EngineFault::AbilityDefinition)?;
        let trigger = ability
            .trigger
            .as_ref()
            .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
        if trigger.event != TriggerEventKind::BecomesBlocking
            || (pair_only && !trigger.observes(TriggerEventKind::BecomesBlocked))
        {
            continue;
        }
        if ability.kind != vizier_content_magic::AbilityKind::Triggered
            || ability.programs.resolution.is_none()
            || !ability
                .active_zones
                .zones
                .contains(&vizier_content_magic::AbilityZone::Battlefield)
            || effect.captured.len() != 1
            || !matches!(effect.captured.last(), Some(TypedValue::Object(_)))
        {
            return Err(EngineFault::UnsupportedTriggerEffect);
        }
        let RulesSource::Object(effect_source) = &effect.source else {
            return Err(EngineFault::UnsupportedTriggerEffect);
        };
        let controller = effect
            .controller
            .ok_or(EngineFault::UnsupportedTriggerEffect)?;
        if delayed_source_applies_to_each_blocker(query.pack.catalog(), ability) {
            observed.extend(
                combat
                    .blockers
                    .iter()
                    .filter(|declaration| {
                        declaration.origin != crate::state::BlockOrigin::PutBlocking
                    })
                    .map(|declaration| super::triggers::ObservedTrigger {
                        address: query.address(),
                        ability: ability.clone(),
                        source: ObjectReference::Live(declaration.blocker),
                        controller,
                        caused_by,
                        captured: Vec::new(),
                    }),
            );
            continue;
        }
        let ObjectReference::Live(source) = effect_source else {
            continue;
        };
        if trigger.subject != vizier_content_magic::TriggerSubject::Source {
            return Err(EngineFault::UnsupportedTriggerEffect);
        }
        if trigger.observes(TriggerEventKind::BecomesBlocked) {
            for declaration in &combat.blockers {
                for attacker in &declaration.attackers {
                    // An entry already blocking does not "block" (rule
                    // 509.3a). Its attacker is blocked by it (rule 509.3d).
                    let other = if declaration.blocker == *source
                        && declaration.origin != crate::state::BlockOrigin::PutBlocking
                        && trigger.observes(TriggerEventKind::BecomesBlocking)
                    {
                        Some(*attacker)
                    } else if *attacker == *source {
                        Some(declaration.blocker)
                    } else {
                        None
                    };
                    if let Some(other) = other {
                        if !trigger.object_filter.as_ref().is_none_or(|predicate| {
                            super::query::predicate_matches(
                                engine,
                                predicate,
                                controller,
                                None,
                                &crate::state::TargetRef::Object(other),
                            )
                        }) {
                            continue;
                        }
                        observed.push(super::triggers::ObservedTrigger {
                            address: query.address(),
                            ability: ability.clone(),
                            source: effect_source.clone(),
                            controller,
                            caused_by,
                            captured: vec![TypedValue::Object(ObjectReference::Live(other))],
                        });
                    }
                }
            }
        } else if combat.blockers.iter().any(|declaration| {
            declaration.origin != crate::state::BlockOrigin::PutBlocking
                && declaration.blocker == *source
        }) {
            observed.push(super::triggers::ObservedTrigger {
                address: query.address(),
                ability: ability.clone(),
                source: effect_source.clone(),
                controller,
                caused_by,
                captured: Vec::new(),
            });
        }
    }
    let mut retained = Vec::with_capacity(observed.len());
    for entry in observed {
        if super::trigger_condition::event::holds_in(query, &entry)? {
            retained.push(entry);
        }
    }
    Ok(retained)
}

pub(in crate::game) fn delayed_source_applies_to_each_blocker(
    catalog: &vizier_content_magic::DefinitionCatalog,
    delayed: &vizier_content_magic::AbilityDefinition,
) -> bool {
    catalog
        .continuous_program_owner(delayed.id)
        .is_some_and(|primary| primary.kind == vizier_content_magic::AbilityKind::Spell)
}

pub(super) fn becomes_blocking_triggers(
    engine: &MagicEngine,
    combat: &CombatState,
    source: ObjectId,
    caused_by: EventSeq,
) -> Result<Vec<super::triggers::ObservedTrigger>, EngineFault> {
    let opponents = combat
        .blockers
        .iter()
        .filter(|declaration| declaration.blocker == source)
        .flat_map(|declaration| declaration.attackers.iter().copied())
        .collect::<Vec<_>>();
    declaration_triggers(
        engine,
        combat,
        source,
        TriggerEventKind::BecomesBlocking,
        &opponents,
        caused_by,
    )
}

fn declaration_triggers(
    engine: &MagicEngine,
    combat: &CombatState,
    source: ObjectId,
    event: TriggerEventKind,
    opponents: &[ObjectId],
    caused_by: EventSeq,
) -> Result<Vec<super::triggers::ObservedTrigger>, EngineFault> {
    let characteristics = engine
        .current_characteristics(source)
        .map_err(|_| EngineFault::Characteristics)?;
    let controller = characteristics
        .controller
        .ok_or(EngineFault::TriggerPlayer)?;
    let mut observed = Vec::new();
    for ability in engine
        .rules_query()
        .ability_instances(source, &characteristics.abilities, |ability| {
            ability
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.observes(event))
        })
        .map_err(|_| EngineFault::Characteristics)?
    {
        let Some(trigger) = ability.trigger.as_ref() else {
            continue;
        };
        if ability.kind != vizier_content_magic::AbilityKind::Triggered
            || ability.programs.resolution.is_none()
            || !ability
                .active_zones
                .zones
                .contains(&vizier_content_magic::AbilityZone::Battlefield)
            // The filter describes the combatant itself, not an opponent.
            || trigger.described_subject().is_some()
            // The declaration collects one trigger for all its members.
            || trigger.subject == TriggerSubject::SimultaneousMatching
            // "Equipped creature becomes blocked" is about the host, and the
            // attachment observer below collects it (rule 509.3c). A
            // creature attachment that is blocked is not its own host.
            || matches!(
                trigger.subject,
                TriggerSubject::AttachedObject
                    | TriggerSubject::AttachedObjectMatching
                    | TriggerSubject::AttachedAttacker
            )
            || !trigger.object_filter.as_ref().is_none_or(|predicate| {
                opponents.iter().any(|opponent| {
                    super::query::predicate_matches(
                        engine,
                        predicate,
                        controller,
                        None,
                        &crate::state::TargetRef::Object(*opponent),
                    )
                })
            })
        {
            continue;
        }
        let entry = super::triggers::ObservedTrigger {
            address: engine.state.active_flow_address(),
            ability: ability.clone(),
            source: ObjectReference::Live(source),
            controller,
            caused_by,
            captured: combat_role_capture::capture(combat, source, &trigger.captures)?,
        };
        if super::trigger_condition::event::holds_in(engine.rules_query(), &entry)? {
            observed.push(entry);
        }
    }
    super::combat_attached_triggers::observe_declaration(
        engine,
        source,
        (event, opponents),
        caused_by,
        &mut observed,
    )?;
    Ok(observed)
}

/// Collects the source's own becomes-blocked triggers (CR 509.1h), including
/// abilities a resolved effect granted it for the turn.
pub(super) fn becomes_blocked_triggers(
    engine: &MagicEngine,
    combat: &CombatState,
    source: ObjectId,
    caused_by: EventSeq,
) -> Result<Vec<super::triggers::ObservedTrigger>, EngineFault> {
    let opponents = combat
        .blockers
        .iter()
        .filter(|declaration| declaration.attackers.contains(&source))
        .map(|declaration| declaration.blocker)
        .collect::<Vec<_>>();
    declaration_triggers(
        engine,
        combat,
        source,
        TriggerEventKind::BecomesBlocked,
        &opponents,
        caused_by,
    )
}

pub(super) fn combat_block_pair_triggers(
    engine: &MagicEngine,
    blocker: ObjectId,
    attacker: ObjectId,
    caused_by: EventSeq,
    combat: &CombatState,
) -> Result<Vec<super::triggers::ObservedTrigger>, EngineFault> {
    let mut observed = Vec::new();
    observe_pair(
        engine,
        attacker,
        blocker,
        CombatPairObservation {
            role: TriggerSubject::CombatAttacker,
            origin: crate::state::BlockOrigin::EffectMadeBlocking,
        },
        caused_by,
        &mut observed,
    )?;
    observe_pair(
        engine,
        blocker,
        attacker,
        CombatPairObservation {
            role: TriggerSubject::CombatBlocker,
            origin: crate::state::BlockOrigin::EffectMadeBlocking,
        },
        caused_by,
        &mut observed,
    )?;
    super::combat_pair_triggers::observe_pairs(
        engine,
        combat,
        &std::iter::once((
            attacker,
            blocker,
            crate::state::BlockOrigin::EffectMadeBlocking,
        )),
        caused_by,
        &mut observed,
    )?;
    let mut pair = combat.clone();
    pair.blockers.retain(|entry| entry.blocker == blocker);
    for entry in &mut pair.blockers {
        entry.attackers.retain(|object| *object == attacker);
        entry.origin = crate::state::BlockOrigin::EffectMadeBlocking;
    }
    observed.extend(delayed_combat_block_triggers(
        engine, &pair, caused_by, true,
    )?);
    Ok(observed)
}

/// The delayed observers of one creature that was put onto the battlefield
/// blocking. Its attacker became blocked by it, and it did not block.
pub(super) fn put_blocking_triggers(
    engine: &MagicEngine,
    blocker: ObjectId,
    caused_by: EventSeq,
    combat: &CombatState,
) -> Result<Vec<super::triggers::ObservedTrigger>, EngineFault> {
    let mut put = combat.clone();
    put.blockers.retain(|entry| entry.blocker == blocker);
    delayed_combat_block_triggers(engine, &put, caused_by, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::test_support::{BEARS, setup_battlefield_with_pack, supported_playtest_pack};
    use crate::state::{
        AttackOrigin, AttackerAssignment, BlockOrigin, BlockStatus, BlockerAssignment, CombatId,
        CombatStage, DefenderRef, MagicEventKind, PhaseKind, StepKind, TargetRef,
    };
    use vizier_core::{MatchId, PlayerId};
    use vizier_rules::DurationKind;

    #[test]
    fn delayed_combat_observes_each_pair_and_retains_its_opponent() {
        let (mut engine, _, _, attackers, blockers) = setup_battlefield_with_pack(
            MatchId(*b"pair-delay-test1"),
            supported_playtest_pack(),
            &["014ca38f-d4ac-4417-bfa8-785a7d6fce43"],
            &[BEARS, BEARS],
        );
        let source = attackers[0];
        let primary = engine
            .pack
            .abilities(engine.card_definition(source).unwrap())
            .into_iter()
            .find(|ability| {
                ability.trigger.as_ref().is_some_and(|trigger| {
                    trigger.step == Some(vizier_content_magic::TriggerStep::BeginningOfCombat)
                })
            })
            .unwrap();
        let primary_id = primary.id;
        let program = primary.programs.resolution.unwrap();
        let id = engine.state.effects().next_ids(1).unwrap()[0];
        let event = super::super::schedule::triggered_program_event(
            engine.rules_query(),
            id,
            super::super::schedule::ScheduledProgramContext {
                source: ObjectReference::Live(source),
                controller: PlayerId(1),
                provenance_program: program,
            },
            primary_id,
            &TargetRef::Object(source),
            DurationKind::UntilEndOfCombat,
            &[],
        )
        .unwrap();
        let MagicEventKind::EffectCreated(effect) = event else {
            panic!("delayed effect");
        };
        engine.state.effects_mut().insert_with(|_| *effect).unwrap();
        crate::game::test_support::assert_recipient_roots(&engine);
        // The planner stages the combat state, so it must be a real one: a
        // declare blockers step with the source attacking.
        let game = engine.state.active_game_id();
        let flow = engine.active_flow_id();
        let turn = &mut engine
            .state
            .instances
            .get_mut(game)
            .and_then(|game| game.flows.get_mut(flow))
            .expect("active flow")
            .turn;
        turn.phase = PhaseKind::Combat;
        turn.step = Some(StepKind::DeclareBlockers);
        let declared = vizier_core::EventSeq(engine.state.next_event.0 - 1);
        let caused_by = engine.state.next_event;
        let mut combat = CombatState {
            id: CombatId(1),
            phase_owner: PlayerId(1),
            attacking_players: vec![PlayerId(1)],
            defending_players: vec![PlayerId(2)],
            player_attacks: std::collections::BTreeSet::default(),
            declared_defenders: std::collections::BTreeSet::new(),
            had_attackers: true,
            stage: CombatStage::BlockersDeclared,
            attackers: vec![AttackerAssignment {
                attacker: source,
                controller: PlayerId(1),
                origin: AttackOrigin::Declared,
                declared_defender: DefenderRef::Player(PlayerId(2)),
                current_defender: Some(DefenderRef::Player(PlayerId(2))),
                defending_player: PlayerId(2),
                declared_at: declared,
                block_status: BlockStatus::BecameBlocked { event: declared },
                band: None,
                blockers_seen: blockers
                    .iter()
                    .map(|blocker| ObjectReference::Live(*blocker))
                    .collect(),
            }],
            blockers: blockers
                .iter()
                .map(|blocker| BlockerAssignment {
                    blocker: *blocker,
                    controller: PlayerId(2),
                    attackers: vec![source],
                    origin: BlockOrigin::Declared,
                    declared_at: caused_by,
                })
                .collect(),
            damage_step: None,
        };
        let made_blocking =
            combat_block_pair_triggers(&engine, blockers[0], source, caused_by, &combat).unwrap();
        assert_eq!(made_blocking.len(), 1);
        assert_eq!(
            made_blocking[0].captured,
            [TypedValue::Object(ObjectReference::Live(blockers[0]))]
        );
        let observed = delayed_combat_block_triggers(&engine, &combat, caused_by, false).unwrap();
        assert_eq!(observed.len(), 2);
        for (trigger, blocker) in observed.iter().zip(&blockers) {
            assert_eq!(trigger.source, ObjectReference::Live(source));
            assert_eq!(
                trigger.captured,
                [TypedValue::Object(ObjectReference::Live(*blocker))]
            );
            assert!(super::super::trigger_capture_schema::valid(
                &trigger.ability,
                engine.pack.catalog(),
                &trigger.captured
            ));
        }
        // The attacker is blocked by an entry already blocking too (rule
        // 509.3d).
        combat.blockers[0].origin = BlockOrigin::PutBlocking;
        assert_eq!(
            delayed_combat_block_triggers(&engine, &combat, caused_by, false)
                .unwrap()
                .len(),
            2
        );
        combat.blockers = vec![BlockerAssignment {
            blocker: source,
            controller: PlayerId(1),
            attackers: blockers.clone(),
            origin: BlockOrigin::Declared,
            declared_at: caused_by,
        }];
        let blocking = delayed_combat_block_triggers(&engine, &combat, caused_by, false).unwrap();
        assert_eq!(blocking.len(), 2);
        for (trigger, attacker) in blocking.iter().zip(&blockers) {
            assert_eq!(
                trigger.captured,
                [TypedValue::Object(ObjectReference::Live(*attacker))]
            );
        }
    }
}
