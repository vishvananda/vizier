//! Printed control spell: a real mill history crosses its cost threshold.
use crate::common::{issued, issued_payment, pass, region, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const DOMINATION: &str = "fdac480b-03b5-4ece-b42a-e6928b609419";
const MILL: &str = "e0f0f290-c83f-4d97-9f5d-786c7136b0d1";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn both(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "lullmage-domination", stage);
    }
}

fn pay(game: &mut MagicEngine, id: &mut u64, outcome: MagicOutcome) {
    match outcome {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            both(game, "payment");
            let command = game.pending_command_id().expect("payment command");
            assert!(matches!(
                issued_payment(game, &payment, command),
                MagicOutcome::Committed(_)
            ));
            *id = command.0 + 1;
        }
        other => panic!("expected a payable action: {other:?}"),
    }
}

fn history(grave_count: usize) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("lullmage_domination_sources.jsonl"));
    let mut rows = vec![
        (DOMINATION, A, ZoneKind::Hand),
        (MILL, A, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 7));
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Library), 8));
    rows.extend(std::iter::repeat_n(
        (ISLAND, B, ZoneKind::Library),
        grave_count,
    ));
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
    let mut game = MagicEngine::new_puzzle(
        MatchId([26; 16]),
        [26; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    assert!(region(&game, B, ZoneKind::Graveyard).is_empty());
    tap_mana(&mut game, &mut id, A, ISLAND, 2);
    let mill = object_in(&game, Some(A), ZoneKind::Hand, MILL);
    let out = issued(
        &mut game,
        &mut id,
        A,
        &MagicCommand::CastSpell { object: mill },
    );
    pay(&mut game, &mut id, out);
    resolve(&mut game, &mut id);
    assert_eq!(region(&game, B, ZoneKind::Graveyard).len(), grave_count);
    both(&game, "mill resolved");
    (game, id)
}

fn total_spent(game: &MagicEngine) -> i64 {
    let object = object_in(game, None, ZoneKind::Stack, DOMINATION);
    let flow = game.state().active_flow_context().unwrap();
    let state = flow.objects().find(|(id, _)| *id == object).unwrap().1;
    let ObjectRole::Spell(spell) = &state.role else {
        panic!("spell on stack")
    };
    spell.payment.payments.iter().map(|p| p.amount.get()).sum()
}

#[test]
fn printed_domination_uses_target_controllers_seven_or_eight_cards_in_both_roots() {
    for (grave_count, amount) in [(7, 5), (8, 3)] {
        let (mut game, mut id) = history(grave_count);
        tap_mana(&mut game, &mut id, A, ISLAND, amount);
        let card = object_in(&game, Some(A), ZoneKind::Hand, DOMINATION);
        let outcome = issued(
            &mut game,
            &mut id,
            A,
            &MagicCommand::CastSpell { object: card },
        );
        assert!(
            matches!(
                outcome,
                MagicOutcome::Suspended(_) | MagicOutcome::SuspendedVariables(_)
            ),
            "announcement: {outcome:?}"
        );
        let mut saw_x = false;
        let mut saw_target = false;
        let mut saw_payment = false;
        for _ in 0..6 {
            both(&game, "announcement decision");
            game = root(&game, A).expect("independent chooser root");
            id = game.pending_command_id().expect("decision command").0;
            if let Some(choice) = game.pending_variable_decision() {
                assert!(!saw_x);
                assert_eq!(choice.authority, A);
                let command = choice.choose_x(2_i64.into()).expect("X two is offered");
                let result = issued(&mut game, &mut id, A, &command);
                assert!(
                    !matches!(result, MagicOutcome::Rejected(_)),
                    "X: {result:?}"
                );
                saw_x = true;
            } else if let Some(choice) = game.pending_target_decision() {
                assert!(!saw_target);
                assert_eq!(choice.authority, A);
                let target = object_in(&game, None, ZoneKind::Battlefield, BEAR);
                let land = object_in(&game, None, ZoneKind::Battlefield, ISLAND);
                assert!(choice.choose_single(Target::Object(land)).is_none());
                let command = choice
                    .choose_single(Target::Object(target))
                    .expect("bear target");
                let result = issued(&mut game, &mut id, A, &command);
                assert!(
                    !matches!(result, MagicOutcome::Rejected(_)),
                    "target: {result:?}"
                );
                saw_target = true;
            } else if let Some(payment) = game.pending_payment() {
                assert_eq!(payment.authority, A);
                assert!(matches!(
                    issued_payment(&mut game, &payment, ClientCommandId(id)),
                    MagicOutcome::Committed(_)
                ));
                saw_payment = true;
                break;
            } else {
                panic!("announcement ended without payment");
            }
        }
        assert!(saw_x && saw_target && saw_payment);
        assert_eq!(total_spent(&game), i64::try_from(amount).unwrap());
        for viewer in [A, B] {
            both(&game, "spell on stack");
            let mut branch = root(&game, viewer).expect("independent stack root");
            assert_eq!(total_spent(&branch), i64::try_from(amount).unwrap());
            let mut next = 10_000 + u64::from(viewer.0) * 100;
            resolve(&mut branch, &mut next);
            object_in(&branch, Some(A), ZoneKind::Graveyard, DOMINATION);
            let target = object_in(&branch, None, ZoneKind::Battlefield, BEAR);
            assert_eq!(
                branch.current_characteristics(target).unwrap().controller,
                Some(A)
            );
            assert_eq!(region(&branch, B, ZoneKind::Graveyard).len(), grave_count);
            both(&branch, "control effect resolved");
        }
    }
}

#[path = "lullmage_domination/sparse.rs"]
mod sparse;
