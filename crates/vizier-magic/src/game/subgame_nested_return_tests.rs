use super::*;
use crate::state::{ManaUnit, PhaseKind};

pub(super) fn enter_main(engine: &mut MagicEngine, command: &mut u64, player: PlayerId) {
    for _ in 0..40 {
        if engine.active_player() == Some(player)
            && engine.active_flow().turn.phase == PhaseKind::PrecombatMain
            && engine.priority_holder() == Some(player)
        {
            return;
        }
        if let Some(holder) = engine.priority_holder() {
            submit(engine, holder, command, MagicCommand::PassPriority);
        } else {
            let active = engine.active_player().unwrap();
            assert_eq!(
                engine.active_flow().turn.step,
                Some(StepKind::DeclareAttackers)
            );
            submit(
                engine,
                active,
                command,
                MagicCommand::DeclareAttackers {
                    attacker_defenders: Vec::new(),
                    attackers: Vec::new(),
                    defender: if active == PlayerId(1) {
                        PlayerId(2)
                    } else {
                        PlayerId(1)
                    },
                    bands: Vec::new(),
                },
            );
        }
    }
    panic!("did not reach the caster's main phase");
}

fn bring_parent_spell_to_hand(engine: &mut MagicEngine, command: &mut u64) -> ObjectId {
    let parent = engine.state.active_instance().parent.as_ref().unwrap();
    let source = engine
        .state
        .instances
        .get(parent.game)
        .unwrap()
        .flows
        .get(parent.flow)
        .unwrap()
        .stack
        .live_resolving()
        .unwrap();
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            source,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Hand, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let card = batch.transitions[0].successors[0].object.id;
    commit_fixture_event(engine, command, MagicEventKind::ZoneChanged(batch));
    card
}

#[test]
fn nested_subgames_return_to_each_parent_and_preserve_the_outer_aftermath() {
    let mut engine = engine([13, 13]);
    let mut command = 1;
    start(&mut engine, &mut command);
    let child = engine.state.active_game_id();
    keep_opening(&mut engine, &mut command);
    enter_main(&mut engine, &mut command, PlayerId(1));
    let spell = bring_parent_spell_to_hand(&mut engine, &mut command);
    let source = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, FOREST);
    let mana = MagicEventKind::ManaChanged {
        game: child,
        player: PlayerId(1),
        before: Vec::new(),
        after: vec![ManaUnit {
            kind: ManaKind::White,
            amount: 2_i64.into(),
            source: ObjectReference::Live(source),
            produced_by: engine.state.next_event,
            restrictions: Vec::new(),
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: ManaExpiry::Phase,
        }],
    };
    commit_fixture_event(&mut engine, &mut command, mana);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: spell },
    );
    for _ in 0..2 {
        let player = engine.priority_holder().unwrap();
        submit(
            &mut engine,
            player,
            &mut command,
            MagicCommand::PassPriority,
        );
    }
    let grandchild = engine.state.active_game_id();
    assert_ne!(grandchild, child);
    assert_ne!(grandchild, engine.state.root_game);
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("restore nested setup with two suspended parents");
    let mut restored_command = command;
    keep_opening(&mut engine, &mut command);
    keep_opening(&mut restored, &mut restored_command);
    assert_eq!(
        engine.serialization_record(),
        restored.serialization_record()
    );
    assert_eq!(engine.state.active_game_id(), child);
    assert!(matches!(
        engine.state.instances.record(grandchild).unwrap().status(),
        GameInstanceStatus::Retired { .. }
    ));
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 10);
    assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 10);
    assert_eq!(
        engine.state.root_instance().players[&PlayerId(1)]
            .life
            .get(),
        21
    );
    assert!(matches!(
        engine.state.root_instance().execution,
        ExecutionState::SuspendedBySubgame {
            source: ObjectReference::LastKnown(_),
            ..
        }
    ));
    let loss = MagicEventKind::LifeChanged {
        game: child,
        player: PlayerId(1),
        before: 10_i64.into(),
        after: 0_i64.into(),
    };
    commit_fixture_event(&mut engine, &mut command, loss.clone());
    commit_fixture_event(&mut restored, &mut restored_command, loss);
    assert_eq!(
        engine.serialization_record(),
        restored.serialization_record()
    );
    assert_eq!(engine.state.active_game_id(), engine.state.root_game);
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 10);
    assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 19);
    assert_eq!(engine.state.status(), &MatchStatus::InProgress);
    assert!(matches!(
        engine.state.instances.record(child).unwrap().status(),
        GameInstanceStatus::Retired { .. }
    ));
    object_in(&engine, Some(PlayerId(1)), ZoneKind::Library, SHAHRAZAD);
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
    MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
        .expect("restore retired parent and grandchild");
}

#[test]
fn a_child_defeat_from_ordinary_spell_damage_resumes_parent_play() {
    let mut engine = engine_with_cards([7, 7], [BOLT, FOREST]);
    let mut command = 1;
    start(&mut engine, &mut command);
    let child = engine.state.active_game_id();
    keep_opening(&mut engine, &mut command);
    // Fixture mana keeps a stable source while the test casts its seven spells.
    let source = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, FOREST);
    let mana = MagicEventKind::ManaChanged {
        game: child,
        player: PlayerId(1),
        before: Vec::new(),
        after: vec![ManaUnit {
            kind: ManaKind::Red,
            amount: 7_i64.into(),
            source: ObjectReference::Live(source),
            produced_by: engine.state.next_event,
            restrictions: Vec::new(),
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: ManaExpiry::Phase,
        }],
    };
    commit_fixture_event(&mut engine, &mut command, mana);
    for _ in 0..7 {
        if engine.priority_holder() != Some(PlayerId(1)) {
            let holder = engine.priority_holder().unwrap();
            submit(
                &mut engine,
                holder,
                &mut command,
                MagicCommand::PassPriority,
            );
        }
        let card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BOLT);
        cast_target(
            &mut engine,
            PlayerId(1),
            &mut command,
            card,
            Target::Player(PlayerId(2)),
        );
        for _ in 0..2 {
            let holder = engine.priority_holder().unwrap();
            submit(
                &mut engine,
                holder,
                &mut command,
                MagicCommand::PassPriority,
            );
        }
    }
    assert_eq!(engine.state.active_game_id(), engine.state.root_game);
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 21);
    assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 9);
    assert_eq!(engine.state.status(), &MatchStatus::InProgress);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
            .len(),
        7
    );
    assert!(engine.state.instances.get(child).is_none());
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}
