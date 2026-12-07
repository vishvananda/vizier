//! APNAP choices belong to one state-based batch, including ordinary deaths.
use super::*;
use crate::state::{
    ObjectRole, RegionPlacement, RulesSource, ZoneChangeContext, ZoneChangeRequest,
};

pub(in crate::game) fn batch_pending(active_second: bool) -> MagicEngine {
    batch_fixture(active_second, false, false)
}

fn batch_fixture(active_second: bool, lethal_heroes: bool, multiplayer: bool) -> MagicEngine {
    let deck = [SOLDIER, SOLDIER, SOLDIER, HERO, HERO, RIVAL, RIVAL];
    let pack = CardPack::from_json_lines(GENERIC_CARDS).unwrap();
    let deck = deck
        .iter()
        .map(|oracle| pack.id_for_oracle(oracle).unwrap())
        .collect::<Vec<_>>();
    let mut decks = vec![(PlayerId(1), deck.clone()), (PlayerId(2), deck)];
    if multiplayer {
        decks.push((PlayerId(3), vec![pack.id_for_oracle(SOLDIER).unwrap(); 7]));
    }
    let topology = crate::state::TopologyDescriptor {
        players: decks
            .iter()
            .enumerate()
            .map(|(seat, (player, _))| crate::state::PlayerTopology {
                seat: crate::state::SeatId(u32::try_from(seat).unwrap()),
                player: *player,
                starting_life: 20.into(),
            })
            .collect(),
        teams: Vec::new(),
        active_player: PlayerId(1),
        enabled_shared_zones: std::collections::BTreeSet::from([
            ZoneKind::Battlefield,
            ZoneKind::Exile,
            ZoneKind::Command,
        ]),
    };
    let mut engine = MagicEngine::new_with_topology(
        MatchId(*b"legend-rule-0001"),
        [41; 32],
        pack,
        &topology,
        decks,
        4,
    )
    .unwrap();
    if active_second {
        advance_to_next_turn(&mut engine, &mut 1);
    }
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let requests = [PlayerId(1), PlayerId(2)]
        .into_iter()
        .flat_map(|player| engine.objects_in(engine.location(ZoneKind::Hand, Some(player))))
        .copied()
        .filter(|object| engine.card_definition(*object) != engine.pack.id_for_oracle(SOLDIER))
        .map(|object| {
            ZoneChangeRequest::move_to(
                object,
                engine.state.active_game_id(),
                battlefield,
                RegionPlacement::Top,
                ObjectRole::Permanent(crate::state::PermanentState {
                    base_controller: engine.owner(object).unwrap(),
                    controlled_since: engine.state.next_timestamp,
                    tapped: false,
                    tap_state_epoch: engine.state.next_timestamp,
                    phased_out: false,
                    damage: crate::state::DamageState {
                        marked: if lethal_heroes
                            && engine.card_definition(object) == engine.pack.id_for_oracle(HERO)
                        {
                            3.into()
                        } else {
                            0.into()
                        },
                        deathtouch_sources: Vec::new(),
                        last_marked_at: None,
                    },
                    battlefield_timestamp: engine.state.next_timestamp,
                    last_declared_attacker_turn: None,
                }),
            )
        })
        .collect::<Vec<_>>();
    let batch = crate::state::propose_zone_changes(
        &engine.state,
        &ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        },
        &requests,
    )
    .unwrap();
    let meta = meta(&engine, PlayerId(1), 500);
    let outcome = engine.commit(
        meta,
        RulesSource::Rule(super::super::legend_rule::LEGEND_RULE),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    // Seed the setup boundary's receipt just as a recipient root does. All
    // survivor answers below pass through the production submit path.
    engine.idempotency.insert(
        (meta.actor, meta.command_id),
        super::super::StoredOutcome {
            meta,
            command: MagicCommand::PassPriority,
            resumes: Vec::new(),
            outcome,
        },
    );
    engine
}

fn survivor(engine: &MagicEngine, player: PlayerId, oracle: &str) -> ObjectId {
    battlefield(engine, oracle)
        .into_iter()
        .find(|object| engine.owner(*object) == Some(player))
        .unwrap()
}

#[test]
fn legend_batch_collects_apnap_answers_before_one_simultaneous_departure() {
    let mut engine = batch_pending(true);
    let original = engine.state().clone();
    let mut survivors = Vec::new();
    for player in [PlayerId(2), PlayerId(1)] {
        // Reverse name order is a legal choice by the controller (CR 101.4c).
        for (index, oracle) in [RIVAL, HERO].into_iter().enumerate() {
            let choice = pending(&engine);
            assert_eq!(choice.player, player);
            assert_eq!(choice.candidates.len(), if index == 0 { 4 } else { 2 });
            let kept = survivor(&engine, player, oracle);
            survivors.push(kept);
            let action = choice.choose(kept).unwrap();
            let outcome = answer(&mut engine, player, action);
            if survivors.len() < 4 {
                assert!(
                    matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
                    "{outcome:?}"
                );
                assert_eq!(
                    engine.state(),
                    &original,
                    "no state action before all answers"
                );
                engine.validate_in_flight().expect("partial batch");
                engine = MagicEngine::from_serialization_record(
                    engine.pack.clone(),
                    engine.serialization_record(),
                )
                .expect("partial batch checkpoint");
                let projected = engine.project(pending(&engine).player);
                assert_eq!(
                    projected.object_choice.unwrap().chosen.len(),
                    survivors.len()
                );
            } else {
                let MagicOutcome::Committed(batch) = outcome else {
                    panic!("{outcome:?}")
                };
                let moves = batch
                    .events
                    .iter()
                    .filter_map(|event| match &event.kind {
                        MagicEventKind::ZoneChanged(batch) => Some(batch),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                assert_eq!(moves.len(), 1);
                assert!(moves[0].simultaneous);
                assert_eq!(moves[0].transitions.len(), 4);
            }
        }
    }
    assert!(engine.pending_object_choice_decision().is_none());
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        4
    );
    for kept in survivors {
        assert!(engine.state.objects().get(kept).is_some());
    }
}

#[test]
fn legend_batch_refuses_repeated_and_out_of_apnap_retained_answers() {
    let engine = batch_pending(true);
    let earlier = survivor(&engine, PlayerId(2), HERO);
    let later = survivor(&engine, PlayerId(1), HERO);
    assert!(super::super::legend_rule::choice_after(&engine, &[later]).is_none());
    assert!(super::super::legend_rule::choice_after(&engine, &[earlier, earlier]).is_none());
    assert!(super::super::legend_rule::choice_after(&engine, &[earlier, later]).is_none());
    assert!(super::super::legend_rule::choice_after(&engine, &[earlier]).is_some());
}

#[test]
fn legend_batch_combines_lethal_damage_and_legend_deaths_without_duplicates() {
    let mut engine = batch_fixture(false, true, false);
    let state = engine.state().clone();
    for index in 0..4 {
        let choice = pending(&engine);
        let outcome = answer(
            &mut engine,
            choice.player,
            choice.choose(choice.candidates[0]).unwrap(),
        );
        if index < 3 {
            assert!(
                matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
                "{outcome:?}"
            );
            assert_eq!(engine.state(), &state);
        } else {
            let MagicOutcome::Committed(batch) = outcome else {
                panic!("{outcome:?}")
            };
            let moves = batch
                .events
                .iter()
                .filter_map(|event| match &event.kind {
                    MagicEventKind::ZoneChanged(batch) => Some(batch),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(moves.len(), 1);
            assert_eq!(
                moves[0].transitions.len(),
                6,
                "four lethal heroes and two rival legend victims"
            );
            let departed = moves[0]
                .transitions
                .iter()
                .map(|row| row.old_object)
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(departed.len(), 6);
        }
    }
    assert!(battlefield(&engine, HERO).is_empty());
    assert_eq!(battlefield(&engine, RIVAL).len(), 2);
}

#[test]
fn legend_batch_concession_rederives_choices_after_departure_without_early_deaths() {
    let mut engine = batch_fixture(true, false, true);
    let first = pending(&engine);
    let outcome = answer(
        &mut engine,
        first.player,
        first.choose(first.candidates[0]).unwrap(),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
        "{outcome:?}"
    );
    let old_meta = engine.in_flight.as_ref().unwrap().meta;
    let outcome = engine.submit(meta(&engine, PlayerId(1), 900), MagicCommand::Concede);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        engine.participating_players(),
        vec![PlayerId(2), PlayerId(3)]
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        4
    );
    assert_eq!(pending(&engine).player, PlayerId(2));
    assert!(
        engine
            .project(PlayerId(2))
            .object_choice
            .unwrap()
            .chosen
            .is_empty()
    );
    assert_eq!(
        engine
            .idempotency
            .get(&(old_meta.actor, old_meta.command_id))
            .unwrap()
            .outcome,
        MagicOutcome::DecisionAborted
    );
    engine =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .unwrap();
    for _ in 0..2 {
        let choice = pending(&engine);
        let outcome = answer(
            &mut engine,
            choice.player,
            choice.choose(choice.candidates[0]).unwrap(),
        );
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "{outcome:?}"
        );
    }
    assert!(engine.pending_object_choice_decision().is_none());
}
