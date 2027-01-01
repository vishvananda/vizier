//! Public resolution choices scoped to the source incarnation.
use crate::common::{issued, pass, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{
    DecisionValue, LAST_CHOSEN_PLAYER, PriorityState, StepKind, TypedValue, ZoneKind,
};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn fixture(cards: &str, oracle: &str) -> MagicEngine {
    let pack = wire_pack(cards);
    let cards = [
        (oracle, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Library),
        (BEAR, B, ZoneKind::Library),
    ]
    .map(|(id, owner, zone)| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .to_vec();
    MagicEngine::new_puzzle(
        MatchId([74; 16]),
        [74; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn keyword(game: &MagicEngine, oracle: &str, word: &str) -> bool {
    let object = object_in(game, None, ZoneKind::Battlefield, oracle);
    let current = game.current_characteristics(object).unwrap();
    game.card_pack()
        .catalog()
        .registries
        .keywords
        .id_for(word)
        .is_some_and(|id| current.keywords.contains(&id))
}

fn check_bear(game: &MagicEngine, power: i64, menace: bool) {
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let current = game.current_characteristics(bear).unwrap();
    assert_eq!(current.power.unwrap().get(), power);
    assert_eq!(current.toughness.unwrap().get(), 2);
    assert_eq!(keyword(game, BEAR, "Menace"), menace);
}

fn answer(game: &mut MagicEngine) -> u64 {
    let choice = game.pending_value_decision().expect("resolution choice");
    assert_eq!(choice.authority, A);
    assert_eq!(choice.player, A);
    assert_eq!(choice.candidates, [DecisionValue::Player(B)]);
    let mut id = game.pending_command_id().unwrap().0;
    let command = MagicCommand::ChooseValue {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        value: DecisionValue::Player(B),
    };
    let outcome = issued(game, &mut id, A, &command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(game.pending_value_decision().is_none());
    id
}

fn attack(game: &mut MagicEngine, mut id: u64, power: i64, menace: bool) {
    check_bear(game, 2, false);
    for _ in 0..6 {
        let context = game.state().active_flow_context().unwrap();
        if !matches!(context.flow().priority, PriorityState::Window { .. }) {
            assert_eq!(context.flow().turn.step, Some(StepKind::DeclareAttackers));
            break;
        }
        assert!(matches!(pass(game, &mut id), MagicOutcome::Committed(_)));
    }
    let command = MagicCommand::DeclareAttackers {
        attackers: vec![object_in(game, None, ZoneKind::Battlefield, BEAR)],
        defender: B,
        attacker_defenders: vec![],
        bands: vec![],
    };
    let outcome = issued(game, &mut id, A, &command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    check_bear(game, power, menace);
}

pub(crate) fn prove(cards: &str, oracle: &str, power: i64, menace: bool, flying: bool) {
    let mut game = fixture(cards, oracle);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        assert_eq!(keyword(&copy, oracle, "Flying"), flying);
        check_bear(&copy, 2, false);
    }
    let mut id = 1;
    for _ in 0..12 {
        let outcome = pass(&mut game, &mut id);
        if game.pending_value_decision().is_some() {
            break;
        }
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    assert!(matches!(
        root_with_graph(&game, B, |graph| {
            assert!(graph.pending);
            assert!(graph.pending_value_choice.is_none());
        }),
        Err(SimulationError::IncompleteKnowledge)
    ));
    assert!(
        root_with_graph(&game, A, |graph| {
            graph.pending_value_choice.as_mut().unwrap().candidates =
                vec![DecisionValue::Player(A)];
        })
        .is_err()
    );
    let mut resumed = root(&game, A).unwrap();
    let next = answer(&mut resumed);
    attack(&mut resumed, next, power, menace);

    let next = answer(&mut game);
    for viewer in [A, B] {
        let mut copy = root_with_graph(&game, viewer, |graph| {
            let selected = graph
                .battlefield
                .iter()
                .flat_map(|row| &row.designations)
                .filter(|d| d.kind == LAST_CHOSEN_PLAYER)
                .collect::<Vec<_>>();
            assert_eq!(selected.len(), 1);
            assert_eq!(selected[0].value, TypedValue::Player(B));
        })
        .unwrap();
        attack(&mut copy, 100, power, menace);
        for forged in 0..3 {
            let rejected = root_with_graph(&game, viewer, |graph| {
                let row = graph
                    .battlefield
                    .iter_mut()
                    .find(|row| {
                        row.designations
                            .iter()
                            .any(|d| d.kind == LAST_CHOSEN_PLAYER)
                    })
                    .unwrap();
                let record = row
                    .designations
                    .iter_mut()
                    .find(|d| d.kind == LAST_CHOSEN_PLAYER)
                    .unwrap();
                if forged == 0 {
                    record.slot = 1;
                } else if forged == 1 {
                    record.value = TypedValue::Bool(true);
                } else {
                    let duplicate = record.clone();
                    row.designations.push(duplicate);
                }
                assert!(vizier_magic_wire::encode_reference_graph(graph).is_err());
            });
            assert!(rejected.is_err());
        }
    }
    attack(&mut game, next, power, menace);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        check_bear(&copy, power, menace);
        assert_eq!(keyword(&copy, oracle, "Flying"), flying);
    }
}
