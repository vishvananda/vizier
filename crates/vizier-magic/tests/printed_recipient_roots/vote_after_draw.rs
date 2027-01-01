//! A ballot that follows other instructions waits with those committed.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome};
use vizier_magic_wire::{PuzzleCard, PuzzleSetup, SimulationError};

const SOURCE: &str = include_str!("vote_after_draw.jsonl");
const PYROMANCER: &str = "b908fad9-25a6-441b-bba8-0d7fc12ee2dc";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn open() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut cards = Vec::new();
    let mut add = |oracle: &str, owner, zone| {
        cards.push(PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        });
    };
    for _ in 0..5 {
        add(MOUNTAIN, A, ZoneKind::Battlefield);
    }
    add(PYROMANCER, A, ZoneKind::Hand);
    add(ISLAND, A, ZoneKind::Hand);
    for player in [A, B] {
        for _ in 0..4 {
            add(ISLAND, player, ZoneKind::Library);
        }
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([89; 16]),
        [89; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

#[test]
fn a_vote_after_a_draw_waits_in_both_recipient_roots() {
    let (mut game, mut id) = open();
    let object = object_in(&game, Some(A), ZoneKind::Hand, PYROMANCER);
    match issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object }) {
        MagicOutcome::SuspendedPayment(payment) => {
            assert!(matches!(
                issued_payment(&mut game, &payment, ClientCommandId(id)),
                MagicOutcome::Committed(_)
            ));
            id += 1;
        }
        outcome => assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}"),
    }
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let resolved = pass(&mut game, &mut id);
    assert!(
        matches!(resolved, MagicOutcome::Committed(_)),
        "{resolved:?}"
    );
    assert_eq!(game.pending_value_decision().unwrap().player, A);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "ballot", "public choice");
    }
    assert!(matches!(
        root(&game, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    // The root of the voter and the game take the same ballot.
    let mut copy = root(&game, A).unwrap();
    let mut local = copy.pending_command_id().unwrap().0;
    id = game.pending_command_id().unwrap().0;
    for (engine, command_id) in [(&mut copy, &mut local), (&mut game, &mut id)] {
        let pending = engine.pending_value_decision().unwrap();
        assert_eq!(pending.player, A);
        let ballot = MagicCommand::ChooseValue {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            value: pending.candidates[0].clone(),
        };
        let next = issued(engine, command_id, A, &ballot);
        assert!(
            matches!(next, MagicOutcome::SuspendedValueChoice(_)),
            "{next:?}"
        );
        assert_eq!(engine.pending_value_decision().unwrap().player, B);
    }
}
