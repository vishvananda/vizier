//! Divert asks the controller of a spell for a payment and then changes the
//! target of that spell (rules 115.7a, 118.12 and 608.2c). The root of each
//! recipient keeps the change that waits after the refused payment.
use crate::common::{pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError, Target,
    TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const DIVERT: &str = "561aed01-322b-4699-b7b0-f4416075aa9b";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SOURCES: &str = include_str!("sequenced_retarget_sources.jsonl");

/// A casts Shock at a creature of B, who holds Divert.
fn fixture() -> MagicEngine {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (SHOCK, A, ZoneKind::Hand),
        (DIVERT, B, ZoneKind::Hand),
        (BEARS, B, ZoneKind::Battlefield),
        (ISLAND, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 3));
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Library), 3));
    rows.extend(std::iter::repeat_n((FOREST, B, ZoneKind::Library), 3));
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([92; 16]),
        [92; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

#[test]
fn new_targets_after_a_payment_survive_both_recipient_roots() {
    let mut game = fixture();
    let mut id = 1;
    let bears = object_in(&game, None, ZoneKind::Battlefield, BEARS);
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
    cast_target(&mut game, &mut id, A, SHOCK, bears);
    let shock = object_in(&game, None, ZoneKind::Stack, SHOCK);
    pass(&mut game, &mut id);
    tap_mana(&mut game, &mut id, B, ISLAND, 1);
    cast_target(&mut game, &mut id, B, DIVERT, shock);
    pass(&mut game, &mut id);
    let payment = pass(&mut game, &mut id);
    let MagicOutcome::SuspendedPayment(asked) = payment else {
        panic!("payment: {payment:?}");
    };
    id = game.pending_command_id().expect("payment command").0;
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::ChoosePayment {
            decision_id: asked.id,
            decision_revision: asked.expected_revision,
            choice: vizier_magic_wire::ManaPaymentChoice::Cancel,
        },
    );
    assert!(matches!(outcome, MagicOutcome::Suspended(_)), "{outcome:?}");

    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "sequenced-retarget", "targets");
    }
    // A view of the other player holds no authority to answer.
    match root(&game, A) {
        Ok(_) | Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer root: {error:?}"),
    }
    let mut copy = root(&game, B).expect("root of the chooser");
    let mut command = copy.pending_command_id().expect("target command").0;
    let pending = copy.pending_target_decision().expect("new target");
    let answer = MagicCommand::ChooseTargets {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        groups: vec![TargetSelection {
            group_id: pending.groups[0].id,
            targets: vec![Target::Player(A)],
            divisions: Vec::new(),
        }],
    };
    let outcome = submit(&mut copy, &mut command, B, answer);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    resolve(&mut copy, &mut command);
    object_in(&copy, None, ZoneKind::Battlefield, BEARS);
    assert_eq!(copy.state().root_instance().players[&A].life.get(), 18);
}
