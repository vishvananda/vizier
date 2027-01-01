use crate::guess::{A, B, BEARS, FOREST, answer, assert_private, deciding, puzzle, settled};
use crate::{common, knight};
use vizier_core::ClientCommandId;
use vizier_magic_wire::state::{DecisionValue, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, SimulationError, Target,
};

const SOURCE: &str = include_str!("liars_pendulum.jsonl");
const PENDULUM: &str = "4f88ddfa-5478-426a-a978-dfc64c687db1";

fn activated(hand: &str) -> MagicEngine {
    let mut game = puzzle(
        SOURCE,
        &[
            (PENDULUM, ZoneKind::Battlefield),
            (FOREST, ZoneKind::Battlefield),
            (FOREST, ZoneKind::Battlefield),
            (hand, ZoneKind::Hand),
        ],
    );
    let mut id = 1;
    knight::tap_mana(&mut game, &mut id, A, FOREST, 2);
    let source = knight::object_in(&game, None, ZoneKind::Battlefield, PENDULUM);
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    };
    let MagicOutcome::Suspended(target) = common::issued(&mut game, &mut id, A, &command) else {
        panic!("target opponent");
    };
    let command = target.choose_single(Target::Player(B)).unwrap();
    let outcome = common::issued(&mut game, &mut id, A, &command);
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        assert!(matches!(
            common::issued_payment(&mut game, &payment, ClientCommandId(id)),
            MagicOutcome::Committed(_)
        ));
        id += 1;
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
    }
    settled(&game);
    assert!(matches!(
        common::pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let outcome = common::pass(&mut game, &mut id);
    assert!(game.pending_value_decision().is_some(), "{outcome:?}");
    game
}

fn ask(game: &mut MagicEngine) {
    let name = game
        .card_pack()
        .catalog()
        .registries
        .card_names
        .id_for("Grizzly Bears")
        .unwrap();
    let mut copy = deciding(game, A);
    for engine in [game, &mut copy] {
        answer(engine, A, DecisionValue::CardName(name));
        let question = engine.project(B).value_choice.unwrap();
        assert_eq!(
            question.candidates,
            [DecisionValue::Bool(false), DecisionValue::Bool(true)]
        );
        assert!(question.labels.iter().all(|s| s.contains("Grizzly Bears")));
        assert!(engine.project(A).value_choice.is_none());
        assert_private(engine, 1);
    }
}

#[test]
fn public_name_private_hand_and_optional_reveal() {
    let mut held = activated(BEARS);
    let mut absent = activated(FOREST);
    ask(&mut held);
    ask(&mut absent);
    assert_eq!(held.project(B).value_choice, absent.project(B).value_choice);
    assert!(matches!(
        knight::root_with_graph(&held, B, |graph| {
            let prior = &mut graph.resolution_progress.as_mut().unwrap().answers;
            assert!(matches!(prior.as_slice(), [DecisionValue::CardName(_)]));
            prior[0] = DecisionValue::Bool(true);
        }),
        Err(SimulationError::InvalidObservation)
    ));
    for (game, present) in [(held, true), (absent, false)] {
        for guess in [false, true] {
            let mut native = game.clone();
            let mut copy = deciding(&native, B);
            for engine in [&mut native, &mut copy] {
                answer(engine, B, DecisionValue::Bool(guess));
                assert!(engine.project(B).value_choice.is_none());
                assert_private(engine, 1);
                let labels = engine.project(A).value_choice.unwrap().labels;
                assert!(labels[1].contains(if guess { "present" } else { "absent" }));
            }
            for reveal in [false, true] {
                let mut branch = native.clone();
                let mut root = deciding(&branch, A);
                for engine in [&mut branch, &mut root] {
                    answer(engine, A, DecisionValue::Bool(reveal));
                    let drew = reveal && guess != present;
                    assert_eq!(
                        common::region(engine, A, ZoneKind::Hand).len(),
                        1 + usize::from(drew)
                    );
                    assert_eq!(
                        common::region(engine, A, ZoneKind::Library).len(),
                        4 - usize::from(drew)
                    );
                    if !reveal {
                        assert_private(engine, 1);
                    }
                    settled(engine);
                }
            }
        }
    }
}
