//! An instruction can foretell a card with no printed foretell ability.
use crate::common::{advance_quietly, issued, issued_payment, pass, submit, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{MagicEventKind, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ANGEL: &str = "f0f7c3df-52f8-4835-a18f-69e56ffa3432";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn enter_main(game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
    for _ in 0..100 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.normal_turn_player == player
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
        {
            return;
        }
        assert!(matches!(
            advance_quietly(game, id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("main phase not reached");
}

fn choice() -> MagicEngine {
    let pack = wire_pack(include_str!("ethereal-valkyrie.jsonl"));
    let mut cards = Vec::new();
    let mut add = |oracle, owner, zone, count| {
        cards.extend(
            std::iter::repeat_with(|| PuzzleCard {
                definition: pack.id_for_oracle(oracle).unwrap(),
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .take(count),
        );
    };
    add(ANGEL, A, ZoneKind::Hand, 1);
    add(BEAR, A, ZoneKind::Hand, 1);
    add(PLAINS, A, ZoneKind::Battlefield, 5);
    add(ISLAND, A, ZoneKind::Battlefield, 1);
    add(FOREST, A, ZoneKind::Battlefield, 1);
    for player in [A, B] {
        add(PLAINS, player, ZoneKind::Library, 4);
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([221; 16]),
        [221; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    enter_main(&mut game, &mut id, A);
    for player in [A, B] {
        root(&game, player).unwrap();
    }
    tap_mana(&mut game, &mut id, A, PLAINS, 5);
    tap_mana(&mut game, &mut id, A, ISLAND, 1);
    let object = object_in(&game, Some(A), ZoneKind::Hand, ANGEL);
    let outcome = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(pending) = outcome {
        assert!(matches!(
            issued_payment(&mut game, &pending, ClientCommandId(id)),
            MagicOutcome::Committed(_)
        ));
        id += 1;
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
    }
    resolve(&mut game, &mut id);
    for player in [A, B] {
        root(&game, player).unwrap();
    }
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::SuspendedObjectGroup(_)
    ));
    assert!(matches!(
        root_with_graph(&game, B, |graph| {
            assert!(graph.pending && graph.pending_object_group.is_none());
        }),
        Err(SimulationError::IncompleteKnowledge)
    ));
    game
}

fn choose_bear(game: &mut MagicEngine) -> u64 {
    let pending = game.pending_object_group_decision().unwrap();
    assert_eq!(
        (pending.authority, pending.minimum, pending.maximum),
        (A, 1, 1)
    );
    assert!(pending.choose(Vec::new()).is_none());
    let bear = object_in(game, Some(A), ZoneKind::Hand, BEAR);
    let drawn = object_in(game, Some(A), ZoneKind::Hand, PLAINS);
    assert!(pending.candidates.contains(&drawn));
    let command = pending.choose(vec![bear]).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, &mut id, A, &command),
        MagicOutcome::Committed(_)
    ));
    id
}

#[test]
fn private_choice_and_later_reduced_cast_survive_both_roots() {
    let mut game = choice();
    let mut chooser = root(&game, A).unwrap();
    choose_bear(&mut chooser);
    choose_bear(&mut game);
    for position in [&chooser, &game] {
        for viewer in [A, B] {
            let mut local = root_with_graph(position, viewer, |graph| {
                let card = graph
                    .zones
                    .iter()
                    .flat_map(|zone| &zone.cards)
                    .find(|row| row.foretold_at.is_some())
                    .unwrap();
                assert_eq!(card.owner, A);
                assert_eq!(
                    card.representation.card_definition(),
                    (viewer == A).then(|| position.card_pack().id_for_oracle(BEAR).unwrap())
                );
            })
            .unwrap();
            let object = object_in(&local, None, ZoneKind::Exile, BEAR);
            let mut id = 1000;
            assert!(matches!(
                submit(&mut local, &mut id, A, MagicCommand::CastSpell { object }),
                MagicOutcome::Rejected(_)
            ));
            // The refused command keeps its identity.
            id += 1;
            enter_main(&mut local, &mut id, B);
            enter_main(&mut local, &mut id, A);
            tap_mana(&mut local, &mut id, A, FOREST, 1);
            let outcome = issued(&mut local, &mut id, A, &MagicCommand::CastSpell { object });
            match outcome {
                MagicOutcome::SuspendedPayment(payment) => {
                    let mut payer = root(&local, A).unwrap();
                    let copy = payer.pending_payment().unwrap();
                    let command = payer.pending_command_id().unwrap();
                    assert!(matches!(
                        issued_payment(&mut payer, &copy, command),
                        MagicOutcome::Committed(_)
                    ));
                    assert!(matches!(
                        issued_payment(&mut local, &payment, ClientCommandId(id)),
                        MagicOutcome::Committed(_)
                    ));
                    id += 1;
                }
                MagicOutcome::Committed(_) => {}
                other => panic!("foretell cast failed: {other:?}"),
            }
            object_in(&local, None, ZoneKind::Stack, BEAR);
            resolve(&mut local, &mut id);
            object_in(&local, None, ZoneKind::Battlefield, BEAR);
        }
    }
}

#[test]
fn missing_exile_time_is_refused_and_departure_reveals_the_card() {
    let mut game = choice();
    let mut id = choose_bear(&mut game);
    for viewer in [A, B] {
        assert!(matches!(
            root_with_graph(&game, viewer, |graph| {
                let card = graph
                    .zones
                    .iter_mut()
                    .flat_map(|zone| &mut zone.cards)
                    .find(|row| row.foretold_at.is_some())
                    .unwrap();
                card.foretold_at = None;
            }),
            Err(SimulationError::InvalidObservation)
        ));
    }
    let object = object_in(&game, None, ZoneKind::Exile, BEAR);
    let MagicOutcome::Committed(batch) = submit(&mut game, &mut id, A, MagicCommand::Concede)
    else {
        panic!("concession failed")
    };
    assert!(batch.events.iter().any(|event| matches!(&event.kind,
        MagicEventKind::ObjectKnowledgeGranted { viewer, grants, .. }
            if *viewer == B && grants.iter().any(|grant| grant.object == object))));
}
