use super::*;
use crate::state::{
    CardSubstrate, ComponentOwner, CounterKindId, DesignationKindId, DesignationOccurrenceId,
    DesignationState, Duration, GameInstanceStatus, MatchStatus, RegionPlacement, TypedValue,
    ZoneChangeRequest,
};

const SHAHRAZAD: &str = "fc04f621-338b-4d4c-bf57-5e5a00d990f0";

#[path = "subgame_nested_return_tests.rs"]
mod nested;

#[path = "subgame_trigger_tests.rs"]
mod triggers;

#[path = "subgame_outside_game_tests.rs"]
mod outside;

#[path = "subgame_concession_tests.rs"]
mod concession;

#[path = "subgame_work_scope_tests.rs"]
mod work_scope;

fn engine(libraries: [usize; 2]) -> MagicEngine {
    engine_with_cards(libraries, [FOREST, FOREST])
}

fn engine_with_cards(libraries: [usize; 2], cards: [&str; 2]) -> MagicEngine {
    engine_with_source(libraries, cards, triggers::ONULET_SOURCE)
}

fn engine_with_source(libraries: [usize; 2], cards: [&str; 2], source: &str) -> MagicEngine {
    let pack = CardPack::subgame_fixture(&format!(
        "{CARDS}\n{}\n{}",
        source,
        include_str!("../../../../fixtures/cards/subgame.jsonl")
    ))
    .unwrap();
    let shahrazad = pack.id_for_oracle(SHAHRAZAD).unwrap();
    let decks = [PlayerId(1), PlayerId(2)]
        .into_iter()
        .zip(libraries)
        .zip(cards)
        .map(|((player, count), oracle)| {
            let mut deck = vec![pack.id_for_oracle(oracle).unwrap(); count];
            deck.push(shahrazad);
            (player, deck)
        })
        .collect::<Vec<_>>();
    let topology =
        TopologyDescriptor::standard_two_player([PlayerId(1), PlayerId(2)], 20_i64.into());
    let mut engine = MagicEngine::new_with_topology(
        MatchId(*b"subgame-return01"),
        [97; 32],
        pack,
        &topology,
        decks,
        1,
    )
    .unwrap();
    let game = engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap();
    game.players.get_mut(&PlayerId(1)).unwrap().unlimited_mana = true;
    game.players.get_mut(&PlayerId(1)).unwrap().life = 21_i64.into();
    game.players.get_mut(&PlayerId(2)).unwrap().life = 19_i64.into();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    engine
}

fn start(engine: &mut MagicEngine, command: &mut u64) {
    let card = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, SHAHRAZAD);
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::CastSpell { object: card },
    );
    pass(engine, PlayerId(1), command);
    pass(engine, PlayerId(2), command);
    assert_ne!(engine.state.active_game_id(), engine.state.root_game);
}

#[test]
fn a_short_subgame_returns_cards_and_applies_the_parent_aftermath_after_restore() {
    for (counts, life) in [([3, 7], [10, 19]), ([7, 3], [21, 9]), ([3, 3], [10, 9])] {
        let mut engine = engine(counts);
        let mut command = 1;
        start(&mut engine, &mut command);
        let child = engine.state.active_game_id();
        let child_address = engine.state.active_flow_address();
        let initial = engine.initial_state().clone();
        let mut restored = MagicEngine::from_serialization_record(
            engine.pack.clone(),
            engine.serialization_record(),
        )
        .expect("restore child opening");
        while let Some(player) = super::super::mulligan::next_player(&engine) {
            let meta = meta(&engine, player, command);
            let outcome = engine.submit(meta, MagicCommand::KeepOpeningHand);
            committed(&outcome);
            assert_eq!(
                restored.submit(meta, MagicCommand::KeepOpeningHand),
                outcome
            );
            command += 1;
        }
        assert_eq!(
            engine.serialization_record(),
            restored.serialization_record()
        );
        assert_eq!(engine.state.active_game_id(), engine.state.root_game);
        assert_eq!(engine.state.status(), &MatchStatus::InProgress);
        assert!(matches!(
            engine.state.instances.record(child).unwrap().status(),
            GameInstanceStatus::Retired { .. }
        ));
        assert!(
            crate::game::query::RulesQuery::for_flow(
                &engine.state,
                child_address,
                &engine.pack,
                &engine.characteristic_rules,
            )
            .is_err(),
            "retired history cannot become a gameplay query"
        );
        for ((player, count), total) in [PlayerId(1), PlayerId(2)].into_iter().zip(counts).zip(life)
        {
            assert_eq!(engine.player(player).unwrap().life, total.into());
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Library, Some(player)))
                    .len(),
                count
            );
        }
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
                .len(),
            1
        );
        assert!(engine.stack_objects().is_empty());
        assert!(engine.active_flow().stack.resolving.is_none());
        assert_eq!(engine.priority_holder(), Some(PlayerId(1)));
        assert_eq!(
            MagicEngine::production_replay(initial, engine.batches())
                .expect("complete return replay"),
            engine.state
        );
    }
}

fn commit_fixture_event(engine: &mut MagicEngine, command: &mut u64, event: MagicEventKind) {
    commit_fixture_events(engine, command, vec![event]);
}

fn commit_fixture_events(engine: &mut MagicEngine, command: &mut u64, events: Vec<MagicEventKind>) {
    let mut outcome = engine.commit(
        MagicCommandMeta {
            origin: crate::CommandOrigin::System,
            ..meta(engine, PlayerId(1), *command)
        },
        RulesSource::Rule(RuleTag(729)),
        events,
    );
    while matches!(outcome, MagicOutcome::WorkYield(_)) {
        outcome = engine.resume_work_untracked().expect("fixture work").1;
    }
    committed(&outcome);
    *command += 1;
}

fn keep_opening(engine: &mut MagicEngine, command: &mut u64) {
    while let Some(player) = super::super::mulligan::next_player(engine) {
        submit(engine, player, command, MagicCommand::KeepOpeningHand);
    }
}

#[test]
fn returning_a_moved_physical_spell_still_finishes_its_parent_program() {
    let mut engine = engine([3, 7]);
    let mut command = 1;
    start(&mut engine, &mut command);
    let parent = engine.state.root_game;
    let spell = engine
        .state
        .instances
        .get(parent)
        .unwrap()
        .flows
        .iter()
        .next()
        .unwrap()
        .1
        .stack
        .live_resolving()
        .unwrap();
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            spell,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Hand, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    commit_fixture_event(
        &mut engine,
        &mut command,
        MagicEventKind::ZoneChanged(batch),
    );
    assert!(matches!(
        engine.state.instances.get(parent).unwrap().execution,
        ExecutionState::SuspendedBySubgame {
            source: ObjectReference::LastKnown(_),
            ..
        }
    ));
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("restore after parent physical spell departure");
    let mut restored_command = command;
    keep_opening(&mut engine, &mut command);
    keep_opening(&mut restored, &mut restored_command);
    assert_eq!(
        engine.serialization_record(),
        restored.serialization_record()
    );
    assert_eq!(engine.state.active_game_id(), parent);
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 10);
    assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 19);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .is_empty()
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
            .len(),
        4
    );
    object_in(&engine, Some(PlayerId(1)), ZoneKind::Library, SHAHRAZAD);
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn child_zone_return_uses_current_owners_and_discards_child_counters() {
    let mut engine = engine([7, 3]);
    let counter = CounterKindId(1);
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .counters
        .insert(counter, 9_i64.into());
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let mut command = 1;
    start(&mut engine, &mut command);
    let child = engine.state.active_game_id();
    let cards = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .to_vec();
    let permanent =
        super::super::actions::permanent(PlayerId(1), engine.state.next_timestamp, false);
    let requests = [
        (cards[0], ZoneKind::Exile, None, ObjectRole::ZoneCard),
        (
            cards[1],
            ZoneKind::Graveyard,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
        ),
        (cards[2], ZoneKind::Battlefield, None, permanent),
    ]
    .map(|(object, zone, player, role)| {
        ZoneChangeRequest::move_to(
            object,
            child,
            engine.location(zone, player),
            RegionPlacement::Top,
            role,
        )
    });
    let batch = engine.zone_batch(&requests).unwrap();
    let permanent = batch.transitions[2].successors[0].object.id;
    commit_fixture_event(
        &mut engine,
        &mut command,
        MagicEventKind::ZoneChanged(batch),
    );
    let designation = DesignationState {
        id: DesignationOccurrenceId(1),
        kind: DesignationKindId(4),
        slot: 0,
        value: TypedValue::Player(PlayerId(1)),
        source: RulesSource::Rule(RuleTag(729)),
        created_at: engine.state.next_timestamp,
        duration: Duration::UntilNextTurn {
            game: child,
            flow: engine.active_flow_id(),
            player: PlayerId(1),
            created_during: engine.active_flow().turn.turn,
        },
    };
    commit_fixture_event(
        &mut engine,
        &mut command,
        MagicEventKind::ObjectDesignationsChanged {
            object: permanent,
            before: vec![].into(),
            after: vec![designation.clone()].into(),
        },
    );
    let mutations = super::super::phasing::phase_out_mutations(&engine, &[permanent]).unwrap();
    commit_fixture_events(&mut engine, &mut command, mutations);
    assert!(matches!(
        &engine.state.objects().get(permanent).unwrap().role,
        ObjectRole::Permanent(value) if value.phased_out
    ));
    let restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("restore child phasing information");
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    let CardSubstrate::Components { components, .. } = &engine
        .state
        .objects()
        .get(cards[3])
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .substrate
    else {
        panic!("physical card")
    };
    let component = components[0];
    commit_fixture_event(
        &mut engine,
        &mut command,
        MagicEventKind::ComponentOwnerChanged {
            component,
            before: ComponentOwner::Player(PlayerId(1)),
            after: ComponentOwner::Player(PlayerId(2)),
        },
    );
    commit_fixture_event(
        &mut engine,
        &mut command,
        MagicEventKind::PlayerCounterChanged {
            game: child,
            player: PlayerId(1),
            kind: counter,
            before: 0_i64.into(),
            after: 4_i64.into(),
        },
    );
    keep_opening(&mut engine, &mut command);
    assert_eq!(engine.state.active_game_id(), engine.state.root_game);
    assert_eq!(
        engine.player(PlayerId(1)).unwrap().counters[&counter].get(),
        9
    );
    assert!(engine.state.instances.get(child).is_none());
    assert!(engine.state.last_known.values().any(|record| {
        record.game == child && record.object.designations.contains(&designation)
    }));
    MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
        .expect("retired turn and player references remain valid without the child runtime");
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
            .len(),
        6
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(2))))
            .len(),
        4
    );
    let changed = engine
        .state
        .components
        .get(component)
        .unwrap()
        .current_object
        .unwrap();
    assert_eq!(engine.owner(changed), Some(PlayerId(2)));
    assert_eq!(
        engine.state.objects().get(changed).unwrap().location,
        engine.location(ZoneKind::Library, Some(PlayerId(2)))
    );
    for zone in [ZoneKind::Battlefield, ZoneKind::Exile] {
        assert!(engine.objects_in(engine.location(zone, None)).is_empty());
    }
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn a_yielded_return_restores_and_retries_without_applying_life_loss_twice() {
    let mut engine = engine([3, 7]);
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .life = 1_i64.into();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let mut command = 1;
    start(&mut engine, &mut command);
    let first = super::super::mulligan::next_player(&engine).unwrap();
    submit(
        &mut engine,
        first,
        &mut command,
        MagicCommand::KeepOpeningHand,
    );
    let last = super::super::mulligan::next_player(&engine).unwrap();
    engine.set_work_budget(1).unwrap();
    let last_meta = meta(&engine, last, command);
    let safe_state = engine.state.clone();
    let safe_batches = engine.batches.len();
    let mut outcome = engine
        .submit_tracked(last_meta, MagicCommand::KeepOpeningHand)
        .outcome;
    let mut yields = 0;
    let mut returned_yields = 0;
    while matches!(outcome, MagicOutcome::WorkYield(_)) {
        yields += 1;
        assert_eq!(
            engine.state, safe_state,
            "no partially returned state is published"
        );
        assert_eq!(engine.batches.len(), safe_batches);
        returned_yields += usize::from(
            engine.boundary_work.as_ref().unwrap().stage
                == crate::state::BoundaryStage::SubgameReturn,
        );
        assert!(yields < 10, "bounded return progress");
        let mut restored = MagicEngine::from_serialization_record(
            engine.pack.clone(),
            engine.serialization_record(),
        )
        .expect("restore each yielded return boundary");
        let next = engine.resume_work_tracked().unwrap();
        assert_eq!(restored.resume_work_tracked(), Some(next.clone()));
        assert_eq!(
            engine.serialization_record(),
            restored.serialization_record()
        );
        outcome = next.outcome;
    }
    committed(&outcome);
    assert_atomic_commit(&engine, &safe_state, safe_batches, last_meta, &outcome);
    assert!(yields > 0);
    assert!(
        returned_yields > 0,
        "yield during the parent return, not only child completion"
    );
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 0);
    assert!(matches!(engine.state.status(), MatchStatus::Ended { .. }));
    let before = engine.serialization_record();
    let retry = engine.submit_tracked(last_meta, MagicCommand::KeepOpeningHand);
    assert!(retry.replayed);
    assert_eq!(retry.outcome, outcome);
    assert_eq!(engine.serialization_record(), before);
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

fn assert_atomic_commit(
    engine: &MagicEngine,
    safe_state: &crate::state::MagicState,
    safe_batches: usize,
    meta: MagicCommandMeta,
    outcome: &MagicOutcome,
) {
    let MagicOutcome::Committed(batch) = outcome else {
        panic!("complete command: {outcome:?}");
    };
    assert_eq!(engine.batches.len(), safe_batches + 1);
    assert_eq!(engine.batches.last(), Some(batch));
    assert_eq!(
        (batch.command, batch.actor, batch.origin),
        (meta.command_id, meta.actor, meta.origin)
    );
    assert_eq!(batch.base_revision, meta.base_revision);
    assert_eq!(batch.revision.0, meta.base_revision.0 + 1);
    assert_eq!(
        MagicEngine::production_replay(safe_state.clone(), std::slice::from_ref(batch)).unwrap(),
        engine.state,
        "the single exported batch contains the entire command"
    );
}

#[test]
fn subgame_return_is_one_atomic_batch_at_every_work_budget() {
    let mut ready = engine([3, 7]);
    let mut command = 1;
    start(&mut ready, &mut command);
    let first = super::super::mulligan::next_player(&ready).unwrap();
    submit(
        &mut ready,
        first,
        &mut command,
        MagicCommand::KeepOpeningHand,
    );
    let last = super::super::mulligan::next_player(&ready).unwrap();
    let meta = meta(&ready, last, command);
    let mut expected = ready.clone();
    let expected_outcome = expected.submit(meta, MagicCommand::KeepOpeningHand);
    for budget in [1, 2, 1000] {
        for mode in [
            crate::ExecutionMode::Checked,
            crate::ExecutionMode::Production,
        ] {
            let mut engine = ready.clone();
            engine.set_work_budget(budget).unwrap();
            engine.set_execution_mode(mode);
            let mut outcome = engine
                .submit_tracked(meta, MagicCommand::KeepOpeningHand)
                .outcome;
            let mut returns = 0;
            for _ in 0..10 {
                if !matches!(outcome, MagicOutcome::WorkYield(_)) {
                    break;
                }
                assert_eq!(engine.state, ready.state);
                assert_eq!(engine.batches, ready.batches);
                returns += usize::from(
                    engine.boundary_work.as_ref().unwrap().stage
                        == crate::state::BoundaryStage::SubgameReturn,
                );
                let mut restored = MagicEngine::from_serialization_record(
                    engine.pack.clone(),
                    engine.serialization_record(),
                )
                .expect("restore unpublished return work");
                restored.set_execution_mode(mode);
                let next = engine.resume_work_tracked().unwrap();
                assert_eq!(restored.resume_work_tracked(), Some(next.clone()));
                outcome = next.outcome;
            }
            assert!(returns > 0);
            assert_eq!(outcome, expected_outcome);
            assert_atomic_commit(&engine, &ready.state, ready.batches.len(), meta, &outcome);
        }
    }
}
