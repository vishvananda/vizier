//! Printed Locket reductions paid on the native game and independent recipient roots.
use crate::common::{
    finish_payment, issued, issued_payment, pass, submit, view_roundtrip_and_root, wire_pack,
};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard,
    PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const LOCKET: &str = "bfbfa8c1-5b03-40bb-8a4c-aedb768cb023";
const YEARLING: &str = "a322ad80-e64b-4e9a-b542-3a036dc14d28";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

#[derive(Clone, Copy, Debug)]
struct Case {
    label: &'static str,
    own: usize,
    opposing: usize,
    lockets: usize,
    locket_owner: PlayerId,
    green: usize,
    white: usize,
    payable: bool,
}

const CASES: &[Case] = &[
    Case {
        label: "no matches, full cost",
        own: 0,
        opposing: 0,
        lockets: 1,
        locket_owner: A,
        green: 1,
        white: 2,
        payable: true,
    },
    Case {
        label: "one match, one generic reduced",
        own: 1,
        opposing: 0,
        lockets: 1,
        locket_owner: A,
        green: 1,
        white: 1,
        payable: true,
    },
    Case {
        label: "one match still needs generic",
        own: 1,
        opposing: 0,
        lockets: 1,
        locket_owner: A,
        green: 1,
        white: 0,
        payable: false,
    },
    Case {
        label: "two matches, two generic reduced",
        own: 2,
        opposing: 0,
        lockets: 1,
        locket_owner: A,
        green: 1,
        white: 0,
        payable: true,
    },
    Case {
        label: "two matches cannot reduce green",
        own: 2,
        opposing: 0,
        lockets: 1,
        locket_owner: A,
        green: 0,
        white: 2,
        payable: false,
    },
    Case {
        label: "opponent matches do not count",
        own: 0,
        opposing: 2,
        lockets: 1,
        locket_owner: A,
        green: 1,
        white: 1,
        payable: false,
    },
    Case {
        label: "opponent's locket does not reduce",
        own: 2,
        opposing: 0,
        lockets: 1,
        locket_owner: B,
        green: 1,
        white: 0,
        payable: false,
    },
    Case {
        label: "two sources each contribute",
        own: 1,
        opposing: 0,
        lockets: 2,
        locket_owner: A,
        green: 1,
        white: 0,
        payable: true,
    },
];

fn fixture(case: Case) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("locket-of-yesterdays-sources.jsonl"));
    let mut rows = vec![
        (YEARLING, A, ZoneKind::Hand),
        (BEARS, A, ZoneKind::Graveyard),
    ];
    rows.extend(std::iter::repeat_n(
        (LOCKET, case.locket_owner, ZoneKind::Battlefield),
        case.lockets,
    ));
    rows.extend(std::iter::repeat_n(
        (YEARLING, A, ZoneKind::Graveyard),
        case.own,
    ));
    rows.extend(std::iter::repeat_n(
        (YEARLING, B, ZoneKind::Graveyard),
        case.opposing,
    ));
    rows.extend(std::iter::repeat_n(
        (FOREST, A, ZoneKind::Battlefield),
        case.green,
    ));
    rows.extend(std::iter::repeat_n(
        (PLAINS, A, ZoneKind::Battlefield),
        case.white,
    ));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("printed definition"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([226; 16]),
        [226; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("printed puzzle");
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
        || game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn play(mut game: MagicEngine, mut id: u64, case: Case, recipient: bool) {
    tap_mana(&mut game, &mut id, A, FOREST, case.green);
    tap_mana(&mut game, &mut id, A, PLAINS, case.white);
    let spell = object_in(&game, Some(A), ZoneKind::Hand, YEARLING);
    let command = MagicCommand::CastSpell { object: spell };
    // For negative controls, submit directly so rejection is observable even if
    // the recipient action issuer omits commands it already knows cannot pay.
    let outcome = if recipient && case.payable {
        issued(&mut game, &mut id, A, &command)
    } else {
        submit(&mut game, &mut id, A, command)
    };
    if !case.payable {
        match outcome {
            MagicOutcome::Rejected(CommandRejection::CannotPay) => {}
            MagicOutcome::SuspendedPayment(payment) => {
                id = game.pending_command_id().expect("pending cast").0;
                let outcome = submit(
                    &mut game,
                    &mut id,
                    A,
                    MagicCommand::ChoosePayment {
                        decision_id: payment.id,
                        decision_revision: payment.expected_revision,
                        choice: ManaPaymentChoice::auto_pay(),
                    },
                );
                assert!(
                    matches!(outcome, MagicOutcome::Rejected(CommandRejection::CannotPay)),
                    "{}: {outcome:?}",
                    case.label
                );
            }
            other => panic!("{} must not be payable: {other:?}", case.label),
        }
        object_in(&game, Some(A), ZoneKind::Hand, YEARLING);
        return;
    }
    match outcome {
        MagicOutcome::SuspendedPayment(payment) if recipient => {
            for viewer in [A, B] {
                view_roundtrip_and_root(&game, viewer, case.label, "payment");
            }
            id = game.pending_command_id().expect("pending cast").0;
            issued_payment(&mut game, &payment, ClientCommandId(id));
            id += 1;
        }
        outcome => finish_payment(&mut game, &mut id, outcome),
    }
    let remaining = game.state().root_instance().players[&A]
        .mana
        .iter()
        .map(|unit| unit.amount.get())
        .sum::<i64>();
    assert_eq!(
        remaining, 0,
        "{} pays exactly the supplied mana",
        case.label
    );
    resolve(&mut game, &mut id);
    let permanent = object_in(&game, None, ZoneKind::Battlefield, YEARLING);
    let characteristics = game.current_characteristics(permanent).unwrap();
    assert_eq!(characteristics.power.unwrap().get(), 2);
    assert_eq!(characteristics.toughness.unwrap().get(), 4);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, case.label, "resolved");
    }
}

#[test]
fn printed_locket_name_reductions_pay_on_native_and_both_recipient_roots() {
    for &case in CASES {
        let (game, id) = fixture(case);
        play(game.clone(), id, case, false);
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, case.label, "initial");
            let copy = root(&game, viewer).expect("independent serialized recipient root");
            play(copy, 10_000 + u64::from(viewer.0) * 100, case, true);
        }
    }
}
