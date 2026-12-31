use super::*;
use crate::game::subgame_start;
use crate::state::{ExecutionState, GameInstanceStatus, MatchStatus, PlayerTopology, SeatId};
use vizier_content_magic::{ResolutionSubgameDefinition, SubgameDeckSource, SubgameResultPlayers};

fn parent_with_spell(player_count: u32) -> (MagicEngine, ObjectId, crate::state::SpellState) {
    parent_with_library_policy(player_count, 10, false)
}

fn parent_with_library_policy(
    player_count: u32,
    library_size: usize,
    ante: bool,
) -> (MagicEngine, ObjectId, crate::state::SpellState) {
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{SCOPE_CARDS}")).expect("pack");
    let soldier = pack.id_for_oracle(SOLDIER).unwrap();
    let players = (1..=player_count).map(PlayerId).collect::<Vec<_>>();
    let mut topology =
        TopologyDescriptor::standard_two_player([PlayerId(1), PlayerId(2)], GameInt::new(30));
    topology.players = players
        .iter()
        .enumerate()
        .map(|(index, player)| PlayerTopology {
            seat: SeatId(u32::try_from(index).unwrap()),
            player: *player,
            starting_life: GameInt::new(30 + i64::try_from(index).unwrap() * 5),
        })
        .collect();
    if ante {
        topology.enabled_shared_zones.insert(ZoneKind::Ante);
    }
    let decks = players
        .iter()
        .map(|player| (*player, vec![soldier; library_size + 7]))
        .collect();
    let mut engine =
        MagicEngine::new_with_topology(MatchId([63; 16]), [64; 32], pack, &topology, decks, 7)
            .expect("parent game");
    for player in engine
        .state
        .instances
        .get_mut(engine.state.active_game_id())
        .unwrap()
        .players
        .values_mut()
    {
        player.life = 11_i64.into();
        player.unlimited_mana = true;
    }
    reset_history(&mut engine);
    let card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SOLDIER);
    committed(&engine.submit(
        meta(&engine, PlayerId(1), 1),
        MagicCommand::CastSpell { object: card },
    ));
    let object = object_in(&engine, None, ZoneKind::Stack, SOLDIER);
    let ObjectRole::Spell(spell) = engine.state.objects().get(object).unwrap().role.clone() else {
        panic!("spell")
    };
    reset_history(&mut engine);
    (engine, object, spell.into_inner())
}

#[test]
fn subgame_ante_uses_fresh_zones_and_tolerates_empty_libraries() {
    for (ante, library_size) in [(false, 10), (true, 10), (true, 1), (true, 0)] {
        let (mut engine, object, spell) = parent_with_library_policy(2, library_size, ante);
        let before = engine.state.clone();
        let command_meta = meta(&engine, PlayerId(1), 2);
        committed(&subgame_start::begin(
            &mut engine,
            command_meta,
            object,
            &spell,
            ResolutionSubgameDefinition {
                decks: SubgameDeckSource::Libraries,
                result_players: SubgameResultPlayers::Nonwinners,
            },
        ));
        let context = engine.state.active_flow_context().unwrap();
        let child_ante = context.location(ZoneKind::Ante, None);
        assert_eq!(child_ante.is_some(), ante);
        let anted = usize::from(ante && library_size > 0);
        if let Some(location) = child_ante {
            assert_eq!(context.objects_in(location).unwrap().len(), 2 * anted);
            let parent = engine
                .state
                .flow_context(before.active_flow_address())
                .unwrap();
            assert!(
                parent
                    .objects_in(parent.location(ZoneKind::Ante, None).unwrap())
                    .unwrap()
                    .is_empty()
            );
        }
        let dealt = (library_size - anted).min(7);
        for player in [PlayerId(1), PlayerId(2)] {
            assert_eq!(
                context
                    .objects_in(context.location(ZoneKind::Hand, Some(player)).unwrap())
                    .unwrap()
                    .len(),
                dealt
            );
            assert_eq!(
                engine.player(player).unwrap().failed_draw_attempts,
                u32::try_from(7 - dealt).unwrap()
            );
        }
        let restored = MagicEngine::from_serialization_record(
            engine.pack.clone(),
            engine.serialization_record(),
        )
        .unwrap();
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        assert_eq!(
            MagicEngine::production_replay(before, engine.batches()).unwrap(),
            engine.state
        );
    }
}

#[test]
fn subgame_start_transfers_libraries_without_copying_parent_resources() {
    for count in [2, 3, 4] {
        let (mut engine, object, spell) = parent_with_spell(count);
        let capture_base = engine.clone();
        let mut projection = crate::ViewerProjection::for_player_view(PlayerId(1), 7);
        let _ = engine.project_with(&mut projection);
        let mut bindings = crate::RecipientHistoryBindings::new(&engine, &projection).unwrap();
        let capture_before = (bindings.clone(), projection.clone());
        let parent = engine.state.active_flow_address();
        let before = engine.state.clone();
        let definition = ResolutionSubgameDefinition {
            decks: SubgameDeckSource::Libraries,
            result_players: SubgameResultPlayers::Nonwinners,
        };
        let command_meta = meta(&engine, PlayerId(1), 2);
        let outcome = subgame_start::begin(&mut engine, command_meta, object, &spell, definition);
        committed(&outcome);
        assert_eq!(
            bindings.capture_committed_batch(
                &capture_base,
                &mut projection,
                engine.batches.last().unwrap(),
            ),
            Err(crate::HistorySourceError::UnsupportedFlow)
        );
        assert_eq!((bindings.clone(), projection.clone()), capture_before);
        // Standalone entry points must pin the native game too: flow arenas in
        // the parent and child may allocate the same local FlowId.
        assert_eq!(
            bindings.baseline(
                &engine,
                &projection,
                crate::recipient::history::HistoryStart::Game
            ),
            Err(crate::HistorySourceError::UnsupportedFlow)
        );
        assert_eq!(
            bindings.capture_event(
                &engine,
                &mut projection,
                &MagicEventKind::PriorityChanged {
                    game: engine.state.active_game_id(),
                    flow: engine.active_flow_id(),
                    before: engine.active_flow().priority.clone(),
                    after: engine.active_flow().priority.clone(),
                }
            ),
            Err(crate::HistorySourceError::UnsupportedFlow)
        );
        assert_eq!((bindings, projection), capture_before);
        let child = engine.state.active_flow_address();
        assert_ne!(child.game, parent.game);
        assert_eq!(engine.state.root_game, parent.game);
        assert_eq!(engine.state.status(), &MatchStatus::InProgress);
        assert_eq!(
            engine.state.active_instance().status,
            GameInstanceStatus::Running
        );
        assert_eq!(engine.state.components.len(), before.components.len());
        assert_eq!(engine.state.objects().len(), before.objects().len());
        assert_eq!(engine.active_flow().priority, PriorityState::Unavailable);
        assert_eq!(
            engine.active_flow().turn.step,
            Some(crate::state::StepKind::Untap)
        );
        let old = before.active_instance();
        let frozen = engine.state.instances.get(parent.game).unwrap();
        assert_eq!(frozen.players, old.players);
        assert_eq!(
            frozen.flows.get(parent.flow).unwrap().stack.resolving,
            Some(ObjectReference::Live(object))
        );
        let ExecutionState::SuspendedBySubgame {
            continuation,
            source,
            result_players,
            ..
        } = &frozen.execution
        else {
            panic!("suspended parent continuation")
        };
        assert_eq!(*source, ObjectReference::Live(object));
        assert_eq!(*result_players, definition.result_players);
        assert_eq!(continuation.program, spell.program);
        assert_eq!(continuation.choices.as_ref(), Some(&spell.choices));
        let parent_context = engine.state.flow_context(parent).unwrap();
        for player in engine.participating_players() {
            assert!(
                parent_context
                    .objects_in(
                        parent_context
                            .location(ZoneKind::Library, Some(player))
                            .unwrap()
                    )
                    .unwrap()
                    .is_empty()
            );
            let child_player = engine.player(player).unwrap();
            assert_eq!(child_player.life, old.players[&player].starting_life);
            assert_ne!(child_player.life, old.players[&player].life);
            assert!(!child_player.unlimited_mana);
            assert!(child_player.designations.is_empty());
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Hand, Some(player)))
                    .len(),
                7
            );
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Library, Some(player)))
                    .len(),
                3
            );
            let projection = engine.project(player);
            assert!(
                projection
                    .players
                    .iter()
                    .filter(|view| view.id != player)
                    .all(|view| view.hand.is_empty())
            );
        }
        let random = engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .find_map(|event| {
                if let MagicEventKind::RandomOutcome(random) = &event.kind {
                    Some(**random)
                } else {
                    None
                }
            })
            .expect("recorded starting-player choice");
        assert_eq!(random.draw.domain, u64::from(count));
        assert_eq!(
            engine.active_player(),
            Some(old.player_ring[usize::try_from(random.draw.result).unwrap()])
        );
        let restored = MagicEngine::from_serialization_record(
            engine.pack.clone(),
            engine.serialization_record(),
        )
        .expect("child setup checkpoint");
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        assert_eq!(
            MagicEngine::production_replay(before, engine.batches()).expect("subgame start replay"),
            engine.state
        );
    }
}

#[test]
fn subgame_uses_configured_starting_hand_after_a_parent_mulligan() {
    let pack = CardPack::subgame_fixture(include_str!("../../../../fixtures/cards/subgame.jsonl"))
        .unwrap();
    let card = pack
        .id_for_oracle("fc04f621-338b-4d4c-bf57-5e5a00d990f0")
        .unwrap();
    let mut topology =
        TopologyDescriptor::standard_two_player([PlayerId(1), PlayerId(2)], 30_i64.into());
    topology.players[1].starting_life = 40_i64.into();
    let mut engine = MagicEngine::new_complete_with_topology(
        MatchId([63; 16]),
        [64; 32],
        pack,
        &topology,
        vec![(PlayerId(1), vec![card; 15]), (PlayerId(2), vec![card; 15])],
        4,
    )
    .unwrap();
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = true;
    reset_history(&mut engine);
    let mut command = 1;
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::Mulligan,
    );
    submit(
        &mut engine,
        PlayerId(2),
        &mut command,
        MagicCommand::KeepOpeningHand,
    );
    let choice = engine.pending_object_group_decision().unwrap();
    committed(&engine.submit(
        meta(&engine, choice.player, command - 1),
        MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: vec![choice.candidates[0]],
        },
    ));
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::KeepOpeningHand,
    );
    while engine.active_flow().turn.phase != crate::state::PhaseKind::PrecombatMain {
        let holder = engine.priority_holder().unwrap();
        pass(&mut engine, holder, &mut command);
    }
    let parent = engine.state.active_game_id();
    assert_eq!(
        engine
            .player(PlayerId(1))
            .unwrap()
            .opening_hand
            .mulligans_taken,
        1
    );
    let source = object_in(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Hand,
        "fc04f621-338b-4d4c-bf57-5e5a00d990f0",
    );
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: source },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    let parent_players = engine.state.active_instance().players.clone();
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .unwrap();
    let last_meta = meta(&engine, PlayerId(2), command);
    let outcome = engine.submit(last_meta, MagicCommand::PassPriority);
    committed(&outcome);
    assert_eq!(
        restored.submit(last_meta, MagicCommand::PassPriority),
        outcome
    );
    assert_ne!(engine.state.active_game_id(), parent);
    for player in [PlayerId(1), PlayerId(2)] {
        let child = engine.player(player).unwrap();
        assert_eq!(child.life, parent_players[&player].starting_life);
        assert_eq!(child.opening_hand.starting_size, 4);
        assert_eq!(child.opening_hand.mulligans_taken, 0);
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(player)))
                .len(),
            4
        );
    }
    assert_eq!(
        engine.state.instances.get(parent).unwrap().players,
        parent_players
    );
    assert_eq!(
        engine.serialization_record(),
        restored.serialization_record()
    );
    let restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .unwrap();
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn subgame_start_rejects_a_stale_or_nonspell_source_atomically() {
    let (mut engine, object, spell) = parent_with_spell(2);
    let definition = ResolutionSubgameDefinition {
        decks: SubgameDeckSource::Libraries,
        result_players: SubgameResultPlayers::Winners,
    };
    let wrong = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SOLDIER);
    let before = engine.serialization_record();
    let command_meta = meta(&engine, PlayerId(1), 2);
    assert!(matches!(
        subgame_start::begin(&mut engine, command_meta, wrong, &spell, definition),
        MagicOutcome::Faulted(crate::EngineFault::StackObject)
    ));
    assert_eq!(engine.serialization_record(), before);
    committed(&subgame_start::begin(
        &mut engine,
        command_meta,
        object,
        &spell,
        definition,
    ));
    let before = engine.serialization_record();
    let command_meta = meta(&engine, PlayerId(1), 3);
    assert!(matches!(
        subgame_start::begin(&mut engine, command_meta, object, &spell, definition),
        MagicOutcome::Faulted(crate::EngineFault::StackObject)
    ));
    assert_eq!(engine.serialization_record(), before);
    let ExecutionState::SuspendedBySubgame { result_players, .. } =
        &engine.state.root_instance().execution
    else {
        panic!("suspended")
    };
    assert_eq!(*result_players, SubgameResultPlayers::Winners);
}

#[test]
fn a_nested_start_keeps_both_parent_continuations() {
    let (mut engine, object, spell) = parent_with_spell(2);
    let definition = ResolutionSubgameDefinition {
        decks: SubgameDeckSource::Libraries,
        result_players: SubgameResultPlayers::Nonwinners,
    };
    let command_meta = meta(&engine, PlayerId(1), 2);
    committed(&subgame_start::begin(
        &mut engine,
        command_meta,
        object,
        &spell,
        definition,
    ));
    let first_child = engine.state.active_flow_address();
    let original_parent = engine.state.root_instance().clone();
    let mut sequence = 3;
    for player in crate::game::mulligan::players(&engine.state) {
        submit(
            &mut engine,
            player,
            &mut sequence,
            MagicCommand::KeepOpeningHand,
        );
    }
    for _ in 0..8 {
        if engine.active_flow().turn.phase == crate::state::PhaseKind::PrecombatMain {
            break;
        }
        let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
            panic!("child priority")
        };
        pass(&mut engine, holder, &mut sequence);
    }
    assert_eq!(
        engine.active_flow().turn.phase,
        crate::state::PhaseKind::PrecombatMain
    );
    let active = engine.active_player().unwrap();
    engine
        .state
        .instances
        .get_mut(first_child.game)
        .unwrap()
        .players
        .get_mut(&active)
        .unwrap()
        .unlimited_mana = true;
    reset_history(&mut engine);
    let card = object_in(&engine, Some(active), ZoneKind::Hand, SOLDIER);
    submit(
        &mut engine,
        active,
        &mut sequence,
        MagicCommand::CastSpell { object: card },
    );
    let source = object_in(&engine, None, ZoneKind::Stack, SOLDIER);
    let ObjectRole::Spell(spell) = engine.state.objects().get(source).unwrap().role.clone() else {
        panic!("child spell")
    };
    let command_meta = meta(&engine, active, sequence);
    committed(&subgame_start::begin(
        &mut engine,
        command_meta,
        source,
        &spell,
        definition,
    ));
    let grandchild = engine.state.active_instance();
    assert_eq!(grandchild.parent.as_ref().unwrap().game, first_child.game);
    assert_ne!(grandchild.id, first_child.game);
    assert_eq!(engine.state.root_instance(), &original_parent);
    assert!(
        matches!(engine.state.instances.get(first_child.game).unwrap().execution, ExecutionState::SuspendedBySubgame { child, .. } if child == grandchild.id)
    );
    assert_eq!(engine.state.status(), &MatchStatus::InProgress);
    assert_eq!(
        grandchild.status,
        GameInstanceStatus::Running,
        "short grandchild draws still wait for first upkeep"
    );
    let restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("nested setup checkpoint");
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
            .expect("nested start replay"),
        engine.state
    );
}
