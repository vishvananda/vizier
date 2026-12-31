//! Printed counter transfers through independently reconstructed resolution decisions.
use crate::common::{issued, pass, wire_pack};
use crate::knight::{object_in, root};
use vizier_content_magic::CounterKind;
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
    ViewerProjection, counter_kind_id,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SOURCE: &str = "a87abe7a-fee9-45fd-b3d8-896e43ed6b3c";
const BOT: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("agents_toolkit.jsonl"));
    let mut rows = vec![
        (SOURCE, A, ZoneKind::Hand, 0),
        (BOT, A, ZoneKind::Hand, 0),
        (FOREST, A, ZoneKind::Battlefield, 0),
        (FOREST, A, ZoneKind::Battlefield, 0),
        (ISLAND, A, ZoneKind::Battlefield, 0),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BOT, player, ZoneKind::Library, 0), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(id, owner, zone, plus_one_counters)| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            plus_one_counters,
            tapped: false,
            attached_to: None,
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([71; 16]),
        [71; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..16 {
        let flow = engine.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return (engine, id);
        }
        assert!(matches!(
            pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("first main phase");
}

fn amount(engine: &MagicEngine, oracle: &str, kind: CounterKind) -> i64 {
    let permanent = object_in(engine, None, ZoneKind::Battlefield, oracle);
    let flow = engine.state().active_flow_context().unwrap();
    let (_, state) = flow.objects().find(|(id, _)| *id == permanent).unwrap();
    state
        .counters
        .get(&counter_kind_id(kind))
        .map_or(0, |n| n.get())
}

fn answer(engine: &mut MagicEngine, value: DecisionValue) -> MagicOutcome {
    let pending = engine.pending_value_decision().unwrap();
    assert_eq!((pending.player, pending.authority), (A, A));
    assert!(pending.candidates.contains(&value));
    let command = MagicCommand::ChooseValue {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        value,
    };
    let mut id = engine.pending_command_id().unwrap().0;
    issued(engine, &mut id, A, &command)
}

fn chooser_root(engine: &MagicEngine) -> MagicEngine {
    let chooser = root(engine, A).expect("chooser recovers the pending prefix");
    assert_eq!(
        chooser.pending_value_decision().unwrap().candidates,
        engine.pending_value_decision().unwrap().candidates
    );
    match root(engine, B) {
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer root: {error:?}"),
        Ok(other) => {
            if let Some(choice) = other.pending_value_decision() {
                let command = MagicCommand::ChooseValue {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                    value: choice.candidates[0],
                };
                assert!(
                    other
                        .player_view_action_for_command(
                            &mut ViewerProjection::for_player_view(B, 7),
                            B,
                            &command,
                        )
                        .is_err()
                );
            }
        }
    }
    chooser
}

// Starting resolution commits its marker. The decision is on that committed
// state, while the next scalar answer can suspend without another mutation.
fn resolve_to_offer(game: &mut MagicEngine, id: &mut u64) {
    crate::knight::resolve(game, id);
    let offer = game.pending_value_decision().expect("optional trigger");
    assert_eq!((offer.player, offer.authority), (A, A));
    assert_eq!(
        offer.candidates,
        [DecisionValue::Bool(false), DecisionValue::Bool(true)]
    );
}

fn prepare(game: &mut MagicEngine, id: &mut u64) {
    for oracle in [SOURCE, BOT] {
        let object = object_in(game, Some(A), ZoneKind::Hand, oracle);
        let outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
        if let MagicOutcome::SuspendedPayment(payment) = outcome {
            let pending = game.pending_command_id().unwrap();
            let result = crate::common::issued_payment(game, &payment, pending);
            assert!(matches!(result, MagicOutcome::Committed(_)));
            *id = pending.0 + 1;
        } else {
            assert!(matches!(outcome, MagicOutcome::Committed(_)));
        }
        crate::knight::resolve(game, id);
    }
}

#[test]
fn agents_toolkit_moves_one_counter_from_both_roots() {
    let (mut engine, mut id) = fixture();
    for viewer in [A, B] {
        root(&engine, viewer).expect("initial root");
    }
    prepare(&mut engine, &mut id);
    for viewer in [A, B] {
        let mut game = root(&engine, viewer).expect("trigger on stack");
        let mut next = 500;
        resolve_to_offer(&mut game, &mut next);
        let mut decline = chooser_root(&game);
        assert!(matches!(
            answer(&mut decline, DecisionValue::Bool(false)),
            MagicOutcome::Committed(_)
        ));
        let kind = CounterKind::Flying;
        assert_eq!(amount(&decline, SOURCE, kind), 1);
        assert_eq!(amount(&decline, BOT, kind), 0);

        assert!(matches!(
            answer(&mut game, DecisionValue::Bool(true)),
            MagicOutcome::SuspendedValueChoice(_)
        ));
        let mut resumed = chooser_root(&game);
        let choices = resumed.pending_value_decision().unwrap().candidates;
        let expected = [
            CounterKind::PlusOnePlusOne,
            CounterKind::Flying,
            CounterKind::Deathtouch,
            CounterKind::Shield,
        ];
        assert_eq!(choices.len(), expected.len());
        for counter in expected {
            assert!(choices.contains(&DecisionValue::CounterKind(counter_kind_id(counter))));
        }
        let selected = DecisionValue::CounterKind(counter_kind_id(kind));
        assert!(matches!(
            answer(&mut resumed, selected),
            MagicOutcome::Committed(_)
        ));
        assert!(matches!(
            answer(&mut game, selected),
            MagicOutcome::Committed(_)
        ));
        for resolved in [&resumed, &game] {
            assert_eq!(amount(resolved, SOURCE, kind), 0);
            assert_eq!(amount(resolved, BOT, kind), 1);
            for seat in [A, B] {
                let copy = root(resolved, seat).expect("completed transfer");
                assert_eq!(amount(&copy, SOURCE, kind), 0);
                assert_eq!(amount(&copy, BOT, kind), 1);
            }
        }
    }
}
