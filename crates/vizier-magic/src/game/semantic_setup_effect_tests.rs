//! These are trusted local construction tests, not a recipient export format.
//! Historical occurrence payloads enter the existing reducer without replaying
//! the spell/ability or recalculating its captured values and timestamps.
use super::*;
use crate::state::{
    AffectedSetPolicy, Duration, EffectId, EffectKind, EffectState, ObjectReference,
    PartAffectedSet, Timestamp,
};

fn scalar(
    setup: &SemanticSetup,
    id: EffectId,
    target: ObjectId,
    value: i64,
    timestamp: Timestamp,
) -> EffectState {
    let MagicEventKind::EffectCreated(mut effect) =
        setup.engine().rules_query().base_power_toughness_effect(
            id,
            &ObjectReference::Live(target),
            PlayerId(1),
            vizier_content_magic::ProgramId::from_index(u32::MAX),
            target,
            (value, Some(value)),
        )
    else {
        unreachable!()
    };
    effect.created_at = Timestamp(1);
    effect.duration = Duration::Permanent;
    let EffectKind::Continuous(parts) = &mut effect.kind else {
        unreachable!()
    };
    parts.parts[0].timestamp = timestamp;
    *effect
}

fn power(engine: &MagicEngine, object: ObjectId) -> (Option<i64>, Option<i64>) {
    let characteristics = engine
        .rules_query()
        .current_characteristics(object)
        .unwrap();
    (
        characteristics.power.map(vizier_core::CheckedI64::get),
        characteristics.toughness.map(vizier_core::CheckedI64::get),
    )
}

fn restore(engine: &MagicEngine) -> MagicEngine {
    MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
        .unwrap()
}

#[test]
fn semantic_setup_effect_order_uses_retained_timestamps_instead_of_install_order() {
    let mut setup = SemanticSetup::new(fresh()).unwrap();
    let bear = place(&mut setup, 971, 0);
    let ids = setup.engine().state.effects().next_ids(2).unwrap();
    // Install the newer occurrence first. Recreating both at "now" would make
    // the last allocated occurrence win and give the wrong 3/3 result.
    let newer = scalar(&setup, ids[0], bear, 5, Timestamp(2));
    let older = scalar(&setup, ids[1], bear, 3, Timestamp(1));
    setup
        .stage(vec![
            MagicEventKind::EffectCreated(Box::new(newer.clone())),
            MagicEventKind::EffectCreated(Box::new(older.clone())),
        ])
        .unwrap();
    let engine = setup.finish().unwrap();
    assert_eq!(power(&engine, bear), (Some(5), Some(5)));
    for mut engine in [engine.clone(), restore(&engine)] {
        assert_eq!(engine.state.effects().get(ids[0]), Some(&newer));
        assert_eq!(engine.state.effects().get(ids[1]), Some(&older));
        knowledge::commit(
            &mut engine,
            MagicEventKind::EffectRemoved {
                effect: ids[0],
                before: Box::new(newer.clone()),
            },
        );
        assert_eq!(power(&engine, bear), (Some(3), Some(3)));
    }
}

#[test]
fn semantic_setup_effect_groups_keep_distinct_captures_and_recipients_atomically() {
    let mut setup = SemanticSetup::new(fresh()).unwrap();
    let bear = place(&mut setup, 971, 0);
    let fragile = place(&mut setup, 974, 0);
    let id = setup.engine().state.effects().next_ids(1).unwrap()[0];
    let mut first = scalar(&setup, id, bear, 3, Timestamp(1));
    let second = scalar(&setup, id, fragile, 6, Timestamp(1));
    let (EffectKind::Continuous(group), EffectKind::Continuous(incoming)) =
        (&mut first.kind, second.kind)
    else {
        unreachable!()
    };
    let offset = u16::try_from(first.captured.len()).unwrap();
    let mut part = incoming.parts[0].clone();
    part.capture_range = part.capture_range.start + offset..part.capture_range.end + offset;
    group.parts.push(part);
    group.affected = AffectedSetPolicy::PerPart(vec![
        PartAffectedSet {
            part: 0,
            objects: vec![ObjectReference::Live(bear)],
        },
        PartAffectedSet {
            part: 1,
            objects: vec![ObjectReference::Live(fragile)],
        },
    ]);
    first.captured.extend(second.captured);
    setup
        .stage(vec![MagicEventKind::EffectCreated(Box::new(first.clone()))])
        .unwrap();
    let engine = setup.finish().unwrap();
    for engine in [engine.clone(), restore(&engine)] {
        assert_eq!(power(&engine, bear), (Some(3), Some(3)));
        assert_eq!(power(&engine, fragile), (Some(6), Some(6)));
        assert_eq!(engine.state.effects().get(id), Some(&first));
        assert!(engine.project(PlayerId(1)).stack.is_empty());
    }
}

#[test]
fn semantic_setup_reserves_effect_dependencies_in_one_existing_transaction() {
    let mut setup = SemanticSetup::new(fresh()).unwrap();
    let bear = place(&mut setup, 971, 0);
    let ids = setup.engine().state.effects().next_ids(2).unwrap();
    let mut first = scalar(&setup, ids[0], bear, 3, Timestamp(1));
    let mut second = scalar(&setup, ids[1], bear, 5, Timestamp(2));
    for (effect, dependency) in [(&mut first, ids[1]), (&mut second, ids[0])] {
        let EffectKind::Continuous(group) = &mut effect.kind else {
            unreachable!()
        };
        group.parts[0].depends_on.push(dependency);
    }
    // Both references exist by transaction validation. Neither a placeholder
    // effect nor an unchecked partial state needs to leave the setup owner.
    setup
        .stage(vec![
            MagicEventKind::EffectCreated(Box::new(first.clone())),
            MagicEventKind::EffectCreated(Box::new(second.clone())),
        ])
        .unwrap();
    let engine = setup.finish().unwrap();
    assert_eq!(engine.state.effects().get(ids[0]), Some(&first));
    assert_eq!(engine.state.effects().get(ids[1]), Some(&second));
    assert_eq!(power(&engine, bear), (Some(5), Some(5)));
    assert_eq!(power(&restore(&engine), bear), power(&engine, bear));
}

#[test]
fn semantic_setup_rejects_dangling_effect_dependencies_and_capture_ranges() {
    for invalid_range in [false, true] {
        let mut setup = SemanticSetup::new(fresh()).unwrap();
        let bear = place(&mut setup, 971, 0);
        let before = setup.engine().serialization_record();
        let ids = setup.engine().state.effects().next_ids(2).unwrap();
        let mut effect = scalar(&setup, ids[0], bear, 5, Timestamp(1));
        let EffectKind::Continuous(group) = &mut effect.kind else {
            unreachable!()
        };
        if invalid_range {
            group.parts[0].capture_range = 0..99;
        } else {
            group.parts[0].depends_on.push(ids[1]);
        }
        assert!(matches!(
            setup.stage(vec![MagicEventKind::EffectCreated(Box::new(effect))]),
            Err(SemanticSetupError::InvalidState(_))
        ));
        assert_eq!(setup.engine().serialization_record(), before);
        assert!(matches!(setup.finish(), Err(SemanticSetupError::Poisoned)));
    }
}

fn tap(engine: &MagicEngine, object: ObjectId, tapped: bool) -> MagicEventKind {
    let ObjectRole::Permanent(before) = &engine.state.objects().get(object).unwrap().role else {
        unreachable!()
    };
    let mut after = before.clone();
    after.tapped = tapped;
    after.tap_state_epoch = engine.state.next_timestamp;
    MagicEventKind::PermanentChanged {
        object,
        before: before.clone(),
        after,
        tapped_by: None,
    }
}

#[test]
fn semantic_setup_retains_conditional_intervals_instead_of_restarting_them() {
    for expired in [true, false] {
        let mut setup = SemanticSetup::new(fresh()).unwrap();
        let bear = place(&mut setup, 971, 0);
        let epoch = setup.engine().state.next_timestamp;
        setup.stage(vec![tap(setup.engine(), bear, true)]).unwrap();
        let id = setup.engine().state.effects().next_ids(1).unwrap()[0];
        let mut effect = scalar(&setup, id, bear, 5, Timestamp(1));
        effect.duration = Duration::WhileSourceRemainsTapped {
            source: ObjectReference::Live(bear),
            tap_state_epoch: if expired {
                Timestamp(epoch.0 - 1)
            } else {
                epoch
            },
        };
        let EffectKind::Continuous(group) = &mut effect.kind else {
            unreachable!()
        };
        group
            .duration_conditions
            .push(vizier_rules::DurationCondition::ObjectIsTapped {
                object: vizier_rules::DurationObject::Source,
            });
        setup
            .stage(vec![MagicEventKind::EffectCreated(Box::new(effect))])
            .unwrap();
        let mut engine = setup.finish().unwrap();
        assert_eq!(
            power(&engine, bear),
            if expired {
                (Some(2), Some(2))
            } else {
                (Some(5), Some(5))
            }
        );
        assert_eq!(engine.state.effects().get(id).is_none(), expired);
        let event = tap(&engine, bear, false);
        knowledge::commit(&mut engine, event);
        let event = tap(&engine, bear, true);
        knowledge::commit(&mut engine, event);
        assert_eq!(power(&engine, bear), (Some(2), Some(2)));
        assert!(engine.state.effects().get(id).is_none());
        assert_eq!(power(&restore(&engine), bear), power(&engine, bear));
    }
}

#[test]
fn semantic_setup_preserves_remaining_shield_capacity_through_future_damage() {
    use crate::game::prevention::{self, DamageResolution};
    use crate::state::{DamageEvent, DamageRecipient, DamageSourceAssignment, TargetRef};
    let mut setup = SemanticSetup::new(fresh()).unwrap();
    let bear = place(&mut setup, 971, 0);
    let id = setup.engine().state.effects().next_ids(1).unwrap()[0];
    let MagicEventKind::EffectCreated(mut shield) = prevention::shield_event(
        setup.engine(),
        id,
        bear,
        PlayerId(1),
        vizier_content_magic::ProgramId::from_index(u32::MAX),
        &TargetRef::Player(PlayerId(1)),
        5,
    )
    .unwrap() else {
        unreachable!()
    };
    let EffectKind::Prevention(value) = &mut shield.kind else {
        unreachable!()
    };
    value.shield = 2.into(); // Three points were consumed before this root.
    shield.created_at = Timestamp(1);
    setup
        .stage(vec![MagicEventKind::EffectCreated(shield.clone())])
        .unwrap();
    let engine = setup.finish().unwrap();
    for mut engine in [engine.clone(), restore(&engine)] {
        assert_eq!(engine.state.effects().get(id), Some(shield.as_ref()));
        let proposal = DamageEvent {
            results: Vec::new(),
            assignments: vec![DamageSourceAssignment {
                source: ObjectReference::Live(bear),
                combat: false,
                deathtouch: false,
                infect: None,
                recipients: vec![DamageRecipient::Player {
                    game: engine.state.active_game_id(),
                    player: PlayerId(1),
                    amount: 3.into(),
                }],
                exceptions: crate::state::DamageExceptions::default(),
            }],
            prevention: Vec::new(),
        };
        let DamageResolution::Complete {
            damage,
            mut mutations,
        } = engine.damage_after_prevention(proposal).unwrap()
        else {
            panic!("single shield has no ordering choice")
        };
        let damage = damage.unwrap();
        assert!(
            matches!(damage.assignments[0].recipients[0], DamageRecipient::Player { amount, .. } if amount.get() == 1)
        );
        mutations.push(MagicEventKind::DamageDealt(damage));
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1000),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: CommandOrigin::System,
        };
        assert!(matches!(
            engine.commit(meta, RulesSource::Rule(RuleTag(104)), mutations),
            MagicOutcome::Committed(_)
        ));
        assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 19);
        assert!(engine.state.effects().get(id).is_none());
    }
}

#[test]
fn semantic_setup_retained_turn_deadline_expires_through_normal_priority_commands() {
    let mut setup = SemanticSetup::new(fresh()).unwrap();
    let bear = place(&mut setup, 971, 0);
    let id = setup.engine().state.effects().next_ids(1).unwrap()[0];
    let mut effect = scalar(&setup, id, bear, 5, Timestamp(1));
    let turn = setup.engine().active_flow().turn.turn;
    effect.duration = Duration::UntilEndOfTurn(crate::state::TurnIdRef {
        game: setup.engine().state.active_game_id(),
        flow: setup.engine().active_flow_id(),
        turn,
    });
    setup
        .stage(vec![MagicEventKind::EffectCreated(Box::new(effect))])
        .unwrap();
    let mut engine = setup.finish().unwrap();
    assert_eq!(power(&engine, bear), (Some(5), Some(5)));
    for _ in 0..64 {
        let (player, command) = crate::game::test_support::empty_board_command(&engine);
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(engine.state.revision.0 + 1000),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        };
        assert!(matches!(
            engine.submit(meta, command),
            MagicOutcome::Committed(_)
        ));
        if engine.active_flow().turn.turn != turn {
            assert_eq!(power(&engine, bear), (Some(2), Some(2)));
            assert_eq!(power(&restore(&engine), bear), power(&engine, bear));
            return;
        }
    }
    panic!("normal commands must cross the retained deadline");
}

#[path = "semantic_setup_effect_mapping_tests.rs"]
mod mapping;
