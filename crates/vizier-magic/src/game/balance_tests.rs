use std::collections::BTreeSet;

use super::*;
use crate::ObjectGroupChoiceKind;
use crate::state::{DiscardCause, ZoneMoveReason};

const BALANCE: &str = "17fa98cd-ed8f-483f-9525-7e989a82ebb2";
const LIBRARY_OF_LENG: &str = "867def48-4be8-4056-bcf1-d6b00450b9a3";

fn cards() -> String {
    format!(
        "{CARDS}\n{}\n{}",
        r#"{"oracle_id":"17fa98cd-ed8f-483f-9525-7e989a82ebb2","name":"Balance","layout":"normal","mana_cost":"{1}{W}","type_line":"Sorcery","oracle_text":"Each player chooses a number of lands they control equal to the number of lands controlled by the player who controls the fewest, then sacrifices the rest. Players discard cards and sacrifice creatures the same way.","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"867def48-4be8-4056-bcf1-d6b00450b9a3","name":"Library of Leng","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"You have no maximum hand size.\nIf an effect causes you to discard a card, discard it, but you may put it on top of your library instead of into your graveyard.","keywords":[],"produced_mana":null}"#,
    )
}

fn three_player_engine() -> (MagicEngine, Driver) {
    let pack = CardPack::from_json_lines(&cards()).expect("Balance card pack");
    let balance = pack.id_for_oracle(BALANCE).expect("Balance definition");
    let forest = pack.id_for_oracle(FOREST).expect("Forest definition");
    let bears = pack.id_for_oracle(BEARS).expect("Bears definition");
    let players = [PlayerId(1), PlayerId(2), PlayerId(3)];
    let topology = crate::state::TopologyDescriptor {
        players: players
            .into_iter()
            .enumerate()
            .map(|(seat, player)| crate::state::PlayerTopology {
                seat: crate::state::SeatId(u32::try_from(seat).expect("seat")),
                player,
                starting_life: CheckedI64::new(20),
            })
            .collect(),
        teams: Vec::new(),
        active_player: PlayerId(1),
        enabled_shared_zones: BTreeSet::from([
            ZoneKind::Battlefield,
            ZoneKind::Exile,
            ZoneKind::Command,
        ]),
    };
    let decks = vec![
        (
            PlayerId(1),
            [vec![balance], vec![forest; 3], vec![bears; 8]].concat(),
        ),
        (PlayerId(2), [vec![forest; 2], vec![bears; 10]].concat()),
        (PlayerId(3), [vec![forest], vec![bears; 11]].concat()),
    ];
    let mut engine = MagicEngine::new_with_topology(
        MatchId(*b"balance-apnap-01"),
        [17; 32],
        pack,
        &topology,
        decks,
        12,
    )
    .expect("three-player game");
    for player in engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("root game")
        .players
        .values_mut()
    {
        player.unlimited_mana = true;
    }
    put_on_battlefield(
        &mut engine,
        &[
            (PlayerId(1), FOREST, 3),
            (PlayerId(1), BEARS, 3),
            (PlayerId(2), FOREST, 2),
            (PlayerId(2), BEARS, 2),
            (PlayerId(3), FOREST, 1),
            (PlayerId(3), BEARS, 1),
        ],
    );
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    (engine, Driver::new())
}

fn put_on_battlefield(engine: &mut MagicEngine, groups: &[(PlayerId, &str, usize)]) {
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let timestamp = engine.state.next_timestamp;
    let mut requests = Vec::new();
    for (player, oracle, count) in groups {
        let definition = engine.pack.id_for_oracle(oracle).expect("definition");
        let objects = engine
            .objects_in(engine.location(ZoneKind::Hand, Some(*player)))
            .iter()
            .copied()
            .filter(|object| engine.card_definition(*object) == Some(definition))
            .take(*count)
            .collect::<Vec<_>>();
        assert_eq!(objects.len(), *count);
        requests.extend(objects.into_iter().map(|object| {
            ZoneChangeRequest::move_to(
                object,
                engine.state.root_game,
                battlefield,
                RegionPlacement::Top,
                ObjectRole::Permanent(PermanentState {
                    base_controller: *player,
                    controlled_since: timestamp,
                    tapped: false,
                    tap_state_epoch: timestamp,
                    phased_out: false,
                    damage: DamageState {
                        marked: CheckedI64::ZERO,
                        deathtouch_sources: Vec::new(),
                        last_marked_at: None,
                    },
                    battlefield_timestamp: timestamp,
                    last_declared_attacker_turn: None,
                }),
            )
        }));
    }
    let batch = propose_zone_changes(
        &engine.state,
        &ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        },
        &requests,
    )
    .expect("battlefield setup");
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(0),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(997)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn enter_main(engine: &mut MagicEngine, driver: &mut Driver) {
    while engine.active_flow().turn.phase != PhaseKind::PrecombatMain
        || engine.active_flow().turn.step.is_some()
    {
        let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
            panic!("unexpected unavailable priority before main")
        };
        driver.commit(engine, holder, MagicCommand::PassPriority);
    }
}

fn resolve_to_group(
    engine: &mut MagicEngine,
    driver: &mut Driver,
) -> crate::PendingObjectGroupDecision {
    loop {
        let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
            panic!("priority while resolving Balance")
        };
        let outcome = driver.submit(
            engine,
            holder,
            MagicCommand::PassPriority,
            "ResolveBalance".to_owned(),
        );
        match outcome {
            MagicOutcome::Committed(_) => driver.next_command += 1,
            MagicOutcome::SuspendedObjectGroup(decision) => return decision,
            other => panic!("Balance resolution: {other:?}"),
        }
    }
}

fn choose_first(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    decision: &crate::PendingObjectGroupDecision,
) -> MagicOutcome {
    let count = usize::try_from(decision.minimum).expect("choice size");
    driver.submit(
        engine,
        decision.player,
        decision
            .choose(decision.candidates[..count].to_vec())
            .expect("legal group choice"),
        "BalanceChoice".to_owned(),
    )
}

fn suspended_group(outcome: MagicOutcome) -> crate::PendingObjectGroupDecision {
    let MagicOutcome::SuspendedObjectGroup(decision) = outcome else {
        panic!("object group choice: {outcome:?}")
    };
    decision
}

#[test]
fn balance_uses_apnap_visibility_and_ordered_simultaneous_batches() {
    let (mut engine, mut driver) = three_player_engine();
    let initial = engine.state.clone();
    enter_main(&mut engine, &mut driver);
    let balance = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BALANCE);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: balance },
    );

    let active_lands = resolve_to_group(&mut engine, &mut driver);
    assert_eq!(active_lands.player, PlayerId(1));
    assert_eq!(
        active_lands.kind,
        ObjectGroupChoiceKind::SacrificePermanents
    );
    assert_eq!((active_lands.minimum, active_lands.maximum), (2, 2));
    let next_lands = suspended_group(choose_first(&mut engine, &mut driver, &active_lands));
    assert_eq!(next_lands.player, PlayerId(2));
    assert_eq!((next_lands.minimum, next_lands.maximum), (1, 1));

    let record = engine.serialization_record();
    engine = MagicEngine::from_serialization_record(engine.pack.clone(), record)
        .expect("Balance choice restores");
    let visible = engine
        .project(PlayerId(2))
        .object_group
        .expect("current chooser sees group");
    assert_eq!(visible.prior_selections.len(), 1);
    assert_eq!(visible.prior_selections[0].player, PlayerId(1));
    assert_eq!(visible.prior_selections[0].objects.len(), 2);

    let middle_discard = suspended_group(choose_first(&mut engine, &mut driver, &next_lands));
    assert_eq!(middle_discard.player, PlayerId(2));
    assert_eq!(middle_discard.kind, ObjectGroupChoiceKind::CleanupDiscard);
    assert_eq!((middle_discard.minimum, middle_discard.maximum), (3, 3));
    let last_discard = suspended_group(choose_first(&mut engine, &mut driver, &middle_discard));
    assert_eq!(last_discard.player, PlayerId(3));
    assert_eq!((last_discard.minimum, last_discard.maximum), (5, 5));
    assert!(
        engine
            .project(PlayerId(3))
            .object_group
            .expect("hidden hand choice")
            .prior_selections
            .is_empty()
    );

    let active_creatures = suspended_group(choose_first(&mut engine, &mut driver, &last_discard));
    assert_eq!(active_creatures.player, PlayerId(1));
    assert_eq!((active_creatures.minimum, active_creatures.maximum), (2, 2));
    let next_creatures = suspended_group(choose_first(&mut engine, &mut driver, &active_creatures));
    assert_eq!(next_creatures.player, PlayerId(2));
    let visible = engine
        .project(PlayerId(2))
        .object_group
        .expect("later creature chooser");
    assert_eq!(visible.prior_selections.len(), 1);
    assert_eq!(visible.prior_selections[0].player, PlayerId(1));

    let outcome = choose_first(&mut engine, &mut driver, &next_creatures);
    let MagicOutcome::Committed(batch) = outcome else {
        panic!("Balance commits: {outcome:?}")
    };
    for player in [PlayerId(1), PlayerId(2), PlayerId(3)] {
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(player)))
                .len(),
            5
        );
        assert_eq!(controlled_type_count(&engine, player, "Land"), 1);
        assert_eq!(controlled_type_count(&engine, player, "Creature"), 1);
    }
    let zone_batches = batch
        .events
        .iter()
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(batch),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        zone_batches
            .iter()
            .map(|batch| batch.transitions.len())
            .collect::<Vec<_>>(),
        vec![3, 8, 3, 1]
    );
    assert!(zone_batches.iter().all(|batch| batch.simultaneous));
    for batch in [zone_batches[0], zone_batches[2]] {
        assert!(
            batch
                .transitions
                .iter()
                .all(|transition| transition.reason == ZoneMoveReason::Sacrifice)
        );
    }
    assert!(
        zone_batches[1].transitions.iter().all(|transition| {
            transition.reason == ZoneMoveReason::Discard(DiscardCause::Effect)
        })
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("Balance replay"),
        engine.state
    );
}

fn controlled_type_count(engine: &MagicEngine, player: PlayerId, card_type: &str) -> usize {
    let card_type = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for(card_type)
        .expect("card type");
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .filter(|object| {
            engine
                .current_characteristics(**object)
                .is_ok_and(|current| {
                    current.controller == Some(player)
                        && current.type_line.card_types.contains(&card_type)
                })
        })
        .count()
}

#[test]
fn balance_discard_uses_library_of_leng_replacement() {
    let source = cards();
    let first = [BALANCE, FOREST, BEARS, BEARS, BEARS, BEARS, BEARS];
    let second = [LIBRARY_OF_LENG, FOREST, BEARS, BEARS, BEARS, BEARS, BEARS];
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"balance-leng-001"),
        &source,
        &first,
        &second,
        7,
    );
    for player in engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("root game")
        .players
        .values_mut()
    {
        player.unlimited_mana = true;
    }
    put_on_battlefield(
        &mut engine,
        &[
            (PlayerId(1), FOREST, 1),
            (PlayerId(1), BEARS, 3),
            (PlayerId(2), LIBRARY_OF_LENG, 1),
            (PlayerId(2), FOREST, 1),
        ],
    );
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let initial = engine.state.clone();
    let mut driver = Driver::new();
    enter_main(&mut engine, &mut driver);
    let balance = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BALANCE);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: balance },
    );

    let hand = resolve_to_group(&mut engine, &mut driver);
    assert_eq!(hand.player, PlayerId(2));
    assert_eq!(hand.kind, ObjectGroupChoiceKind::CleanupDiscard);
    assert_eq!((hand.minimum, hand.maximum), (3, 3));
    let outcome = choose_first(&mut engine, &mut driver, &hand);
    let MagicOutcome::SuspendedDiscardPlacement(placement) = outcome else {
        panic!("Library of Leng placement: {outcome:?}")
    };
    assert_eq!(placement.player, PlayerId(2));
    assert_eq!(placement.cards.len(), 3);
    assert!(engine.project(PlayerId(1)).discard_placement.is_none());
    assert!(engine.project(PlayerId(2)).discard_placement.is_some());

    let record = engine.serialization_record();
    engine = MagicEngine::from_serialization_record(engine.pack.clone(), record)
        .expect("Balance replacement restores");
    let command = placement
        .choose(vec![placement.cards[0]])
        .expect("put one discard on library");
    let outcome = driver.submit(
        &mut engine,
        PlayerId(2),
        command,
        "BalanceLibraryOfLeng".to_owned(),
    );
    let MagicOutcome::SuspendedObjectGroup(creature) = outcome else {
        panic!("creature choice follows discard placement: {outcome:?}")
    };
    assert_eq!(creature.player, PlayerId(1));
    assert_eq!(creature.kind, ObjectGroupChoiceKind::SacrificePermanents);
    assert_eq!((creature.minimum, creature.maximum), (3, 3));
    let outcome = choose_first(&mut engine, &mut driver, &creature);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))
            .len(),
        2
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(2))))
            .len(),
        1
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches())
            .expect("Balance with Library replay"),
        engine.state
    );
}

#[test]
fn raging_river_partitions_each_defender_in_multiplayer() {
    let source = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"a2310312-6e1e-4e34-a351-9aef499a810f","name":"Raging River","layout":"normal","mana_cost":"{R}{R}","type_line":"Enchantment","oracle_text":"Whenever one or more creatures you control attack, each defending player divides all creatures without flying they control into a \"left\" pile and a \"right\" pile. Then, for each attacking creature you control, choose \"left\" or \"right.\" That creature can't be blocked this combat except by creatures with flying and creatures in a pile with the chosen label."}"#
    );
    let pack = CardPack::from_json_lines(&source).unwrap();
    let bears = pack.id_for_oracle(BEARS).unwrap();
    let river = pack
        .id_for_oracle("a2310312-6e1e-4e34-a351-9aef499a810f")
        .unwrap();
    let players = [PlayerId(1), PlayerId(2), PlayerId(3)];
    let topology = crate::state::TopologyDescriptor {
        players: players
            .into_iter()
            .enumerate()
            .map(|(seat, player)| crate::state::PlayerTopology {
                seat: crate::state::SeatId(u32::try_from(seat).unwrap()),
                player,
                starting_life: CheckedI64::new(20),
            })
            .collect(),
        teams: Vec::new(),
        active_player: players[0],
        enabled_shared_zones: BTreeSet::from([
            ZoneKind::Battlefield,
            ZoneKind::Exile,
            ZoneKind::Command,
        ]),
    };
    let mut engine = MagicEngine::new_with_topology(
        MatchId(*b"river-three-test"),
        [31; 32],
        pack,
        &topology,
        vec![
            (players[0], vec![river, bears, bears]),
            (players[1], vec![bears; 3]),
            (players[2], vec![bears; 3]),
        ],
        3,
    )
    .unwrap();
    put_on_battlefield(
        &mut engine,
        &[
            (players[0], "a2310312-6e1e-4e34-a351-9aef499a810f", 1),
            (players[0], BEARS, 2),
            (players[1], BEARS, 1),
            (players[2], BEARS, 1),
        ],
    );
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let creatures = |engine: &MagicEngine, player| {
        engine
            .objects_in(battlefield)
            .iter()
            .copied()
            .filter(|object| {
                engine.controller(*object) == Some(player) && engine.is_current_creature(*object)
            })
            .collect::<Vec<_>>()
    };
    let attackers = creatures(&engine, players[0]);
    let blocker_b = creatures(&engine, players[1])[0];
    let blocker_c = creatures(&engine, players[2])[0];
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        players[0],
        MagicCommand::DeclareAttackers {
            attackers: attackers.clone(),
            defender: players[1],
            bands: Vec::new(),
            attacker_defenders: vec![crate::game::AttackerDefender {
                attacker: attackers[1],
                defender: crate::state::DefenderRef::Player(players[2]),
            }],
        },
    );
    let mut decision = loop {
        let outcome = driver.pass_holder(&mut engine);
        if let MagicOutcome::SuspendedObjectChoice(choice) = outcome {
            break choice;
        }
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    };
    assert_eq!(decision.player, players[1]);
    assert_eq!(decision.candidates, vec![blocker_b]);
    let outcome = driver.submit(
        &mut engine,
        players[1],
        decision.choose(blocker_b).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedObjectChoice(next) = outcome else {
        panic!("{outcome:?}")
    };
    decision = next;
    let outcome = driver.submit(&mut engine, players[1], decision.cancel(), String::new());
    let MagicOutcome::SuspendedObjectChoice(next) = outcome else {
        panic!("{outcome:?}")
    };
    decision = next;
    assert_eq!(decision.player, players[2]);
    assert_eq!(decision.candidates, vec![blocker_c]);
    driver.checkpoint(&engine);
    let outcome = driver.submit(&mut engine, players[2], decision.cancel(), String::new());
    let MagicOutcome::SuspendedObjectChoice(next) = outcome else {
        panic!("{outcome:?}")
    };
    decision = next;
    assert_eq!(decision.player, players[0]);
    let outcome = driver.submit(
        &mut engine,
        players[0],
        decision.choose(attackers[0]).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedObjectChoice(next) = outcome else {
        panic!("{outcome:?}")
    };
    driver.commit(&mut engine, players[0], next.cancel());
    assert!(super::super::combat_partition::allows_block(
        &engine,
        blocker_b,
        attackers[0]
    ));
    assert!(!super::super::combat_partition::allows_block(
        &engine,
        blocker_c,
        attackers[0]
    ));
    assert!(super::super::combat_partition::allows_block(
        &engine,
        blocker_c,
        attackers[1]
    ));
    assert!(!super::super::combat_partition::allows_block(
        &engine,
        blocker_b,
        attackers[1]
    ));
}
