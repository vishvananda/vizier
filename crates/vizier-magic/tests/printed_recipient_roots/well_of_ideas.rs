//! Public step captures and trigger ordering through independent recipient roots.
use crate::common::{advance_quietly, issued, issued_payment, region, submit, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticTriggerCapture,
    SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const WELL: &str = "1ed24fc6-b1d5-47f8-a1d1-3243372e0c9f";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn fixture(second_source: bool) -> MagicEngine {
    let pack = wire_pack(include_str!("well_of_ideas.jsonl"));
    let mut rows = vec![(WELL, A, ZoneKind::Hand)];
    if second_source {
        rows.push((WELL, A, ZoneKind::Battlefield));
    }
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 6));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 9));
    }
    let cards = rows
        .into_iter()
        .map(|(id, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([144; 16]),
        [144; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..32 {
        let context = game.state().active_flow_context().unwrap();
        if context.flow().turn.phase == PhaseKind::PrecombatMain
            && game.semantic_reference_graph(A).unwrap().stack.is_empty()
        {
            return game;
        }
        assert!(matches!(
            advance_quietly(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("expected an empty first main phase")
}

fn hands(game: &MagicEngine) -> [usize; 2] {
    [A, B].map(|player| region(game, player, ZoneKind::Hand).len())
}

fn cast(game: &mut MagicEngine, id: &mut u64) {
    tap_mana(game, id, A, ISLAND, 5);
    let object = object_in(game, Some(A), ZoneKind::Hand, WELL);
    let command = MagicCommand::CastSpell { object };
    let MagicOutcome::SuspendedPayment(payment) = issued(game, id, A, &command) else {
        panic!("expected the mana payment")
    };
    let pending = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(game, &payment, pending),
        MagicOutcome::Committed(_)
    ));
    *id = pending.0 + 1;
    resolve(game, id);
}

fn reach_draw(game: &mut MagicEngine, id: &mut u64, active: PlayerId) {
    for _ in 0..64 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.normal_turn_player == active && turn.step == Some(StepKind::Draw) {
            return;
        }
        assert!(matches!(
            advance_quietly(game, id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("missing draw step")
}

fn resolve_draw(game: &mut MagicEngine, id: &mut u64, active: PlayerId, amount: usize) {
    let mut expected = hands(game);
    expected[usize::from(active == B)] += amount;
    let other = if active == A { B } else { A };
    for player in [active, other] {
        assert!(matches!(
            issued(game, id, player, &MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
    }
    assert_eq!(hands(game), expected);
}

fn check_draw(game: &MagicEngine, active: PlayerId, additional: usize) {
    for viewer in [A, B] {
        let mut independent = root_with_graph(game, viewer, |graph| {
            assert_eq!(
                graph.recipient_hand.len(),
                region(game, viewer, ZoneKind::Hand).len()
            );
            assert!(graph.visible_other_hands.is_empty());
            assert_eq!(graph.stack.len(), 1);
            let trigger = graph.stack[0].references.triggered.as_ref().unwrap();
            assert_eq!(trigger.controller, A);
            assert_eq!(trigger.captures, [SemanticTriggerCapture::Player(active)]);
        })
        .unwrap();
        // Model a change of control after placement, leaving the trigger intact.
        let mut changed = root_with_graph(game, viewer, |graph| {
            let source = graph.stack[0].references.source.as_ref().unwrap();
            let well = graph
                .battlefield
                .iter_mut()
                .find(|row| {
                    source == &vizier_magic_wire::SemanticObjectReference::Present(row.handle)
                })
                .unwrap();
            well.permanent.as_mut().unwrap().base_controller = B;
            well.characteristics.controller = Some(B);
        })
        .unwrap();
        resolve_draw(&mut changed, &mut 400, active, additional);
        assert_eq!(hands(&independent), hands(game));
        resolve_draw(&mut independent, &mut 300, active, additional);
        for seat in [A, B] {
            let rebuilt = root(&independent, seat).unwrap();
            assert_eq!(hands(&rebuilt), hands(&independent));
            assert!(
                rebuilt
                    .semantic_reference_graph(seat)
                    .unwrap()
                    .stack
                    .is_empty()
            );
        }
    }
}

#[test]
fn entry_and_both_draw_steps_keep_their_recipients() {
    let mut game = fixture(false);
    assert_eq!(hands(&game), [1, 0]);
    for viewer in [A, B] {
        let mut initial = root(&game, viewer).unwrap();
        cast(&mut initial, &mut 100);
        assert_eq!(hands(&initial), [0, 0]);
        resolve_draw(&mut initial, &mut 110, A, 2);
    }
    let mut id = 100;
    cast(&mut game, &mut id);
    assert_eq!(hands(&game), [0, 0]);
    for viewer in [A, B] {
        let mut entry = root(&game, viewer).unwrap();
        resolve_draw(&mut entry, &mut 200, A, 2);
    }
    resolve(&mut game, &mut id);
    assert_eq!(hands(&game), [2, 0]);

    reach_draw(&mut game, &mut id, B);
    assert_eq!(hands(&game), [2, 1]);
    check_draw(&game, B, 1);
    for viewer in [A, B] {
        let forged = root_with_graph(&game, viewer, |graph| {
            let trigger = graph.stack[0].references.triggered.as_mut().unwrap();
            trigger.captures = vec![SemanticTriggerCapture::Player(A)];
        });
        assert!(matches!(forged, Err(SimulationError::InvalidObservation)));
    }
    resolve_draw(&mut game, &mut id, B, 1);
    reach_draw(&mut game, &mut id, A);
    assert_eq!(hands(&game), [3, 2]);
    check_draw(&game, A, 2);
}

fn order_and_resolve(game: &mut MagicEngine, reverse: bool) {
    let pending = game.pending_trigger_order_decision().unwrap();
    assert_eq!(pending.authority, A);
    assert_eq!(pending.candidates.len(), 2);
    let mut id = game.pending_command_id().unwrap().0;
    let before = game.state().canonical_hash();
    let invalid = MagicCommand::ChooseTriggerOrder {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        order: vec![1, 1],
    };
    assert!(matches!(
        submit(game, &mut id, A, invalid),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(game.state().canonical_hash(), before);
    let mut candidates = pending.candidates.clone();
    if reverse {
        candidates.reverse();
    }
    let command = pending.choose(candidates).unwrap();
    assert!(matches!(
        issued(game, &mut id, A, &command),
        MagicOutcome::Committed(_)
    ));
    for viewer in [A, B] {
        let mut rebuilt = root(game, viewer).unwrap();
        for remaining in [2, 1] {
            let graph = rebuilt.semantic_reference_graph(viewer).unwrap();
            assert_eq!(graph.stack.len(), remaining);
            for row in graph.stack {
                let trigger = row.references.triggered.unwrap();
                assert_eq!(trigger.controller, A);
                assert_eq!(trigger.captures, [SemanticTriggerCapture::Player(B)]);
            }
            resolve_draw(&mut rebuilt, &mut id, B, 1);
        }
        assert_eq!(hands(&rebuilt)[1], 3);
    }
}

#[test]
fn separate_sources_order_at_the_controller_and_each_draw_for_the_turn_player() {
    let mut game = fixture(true);
    let mut id = 100;
    cast(&mut game, &mut id);
    resolve(&mut game, &mut id);
    reach_draw(&mut game, &mut id, B);
    assert_eq!(hands(&game)[1], 1);
    let mut chooser = root(&game, A).unwrap();
    let waiting = root_with_graph(&game, B, |graph| {
        assert!(graph.pending);
        assert!(graph.pending_trigger_order.is_none());
    });
    assert!(matches!(waiting, Err(SimulationError::IncompleteKnowledge)));
    order_and_resolve(&mut chooser, true);
    order_and_resolve(&mut game, false);
}
