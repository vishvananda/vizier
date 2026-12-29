//! Sparse announced X values across real recipient decisions and payments.
use super::{A, B, DOMINATION, ISLAND, MILL, both, pay, total_spent};
use crate::common::{issued, issued_payment, pass, region, submit, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::MatchId;
use vizier_magic_wire::state::{PhaseKind, VariableId, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
    VariableSelection,
};

// Only the six-mana creature qualifies for the discount.
// The five-mana creature is a legal target but costs one mana too much.
const FOUR: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const FIVE: &str = "7744bae4-a8b7-44a5-9b4c-0048ad4cc448";
const SIX: &str = "3ba223b7-743f-4f99-836e-869778fb2e99";

fn sparse_history() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("sparse_sources.jsonl"));
    let mut rows = vec![
        (DOMINATION, A, ZoneKind::Hand),
        (MILL, A, ZoneKind::Hand),
        (FOUR, A, ZoneKind::Battlefield),
        (FIVE, A, ZoneKind::Battlefield),
        (SIX, B, ZoneKind::Battlefield),
    ];
    // Two sources pay for the mill; exactly seven remain for Domination.
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 9));
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Library), 8));
    rows.extend(std::iter::repeat_n((ISLAND, B, ZoneKind::Library), 8));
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
        MatchId([37; 16]),
        [37; 32],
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
    both(&game, "sparse initial");
    assert!(region(&game, B, ZoneKind::Graveyard).is_empty());
    tap_mana(&mut game, &mut id, A, ISLAND, 2);
    let mill = object_in(&game, Some(A), ZoneKind::Hand, MILL);
    let outcome = issued(
        &mut game,
        &mut id,
        A,
        &MagicCommand::CastSpell { object: mill },
    );
    pay(&mut game, &mut id, outcome);
    resolve(&mut game, &mut id);
    assert_eq!(region(&game, B, ZoneKind::Graveyard).len(), 8);
    assert_eq!(region(&game, A, ZoneKind::Graveyard).len(), 1);
    both(&game, "sparse mill resolved");
    tap_mana(&mut game, &mut id, A, ISLAND, 7);
    (game, id)
}

#[test]
fn printed_domination_sparse_x_chooser_rejects_hole_and_casts_both_prices() {
    let (mut game, mut id) = sparse_history();
    let card = object_in(&game, Some(A), ZoneKind::Hand, DOMINATION);
    let outcome = issued(
        &mut game,
        &mut id,
        A,
        &MagicCommand::CastSpell { object: card },
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedVariables(_)),
        "X announcement: {outcome:?}"
    );
    both(&game, "sparse X announcement");

    let mut chooser = root(&game, A).expect("independent X chooser root");
    let choice = chooser.pending_variable_decision().expect("X decision");
    assert_eq!(choice.authority, A);
    assert_eq!(choice.variables.len(), 1);
    let domain = &choice.variables[0];
    assert_eq!(domain.id, VariableId(0));
    assert_eq!(domain.minimum.get(), 4);
    assert_eq!(domain.maximum.get(), 6);
    assert_eq!(
        domain
            .allowed_values
            .iter()
            .map(|v| v.get())
            .collect::<Vec<_>>(),
        vec![4, 6]
    );
    assert!(choice.choose_x(4_i64.into()).is_some());
    assert!(choice.choose_x(5_i64.into()).is_none());
    assert!(choice.choose_x(6_i64.into()).is_some());

    let before = chooser.state().clone();
    let pending_id = chooser.pending_command_id().expect("X command");
    let mut rejected_id = pending_id.0;
    let forged = MagicCommand::ChooseVariables {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        variables: vec![VariableSelection {
            variable: VariableId(0),
            value: 5_i64.into(),
        }],
    };
    assert!(matches!(
        submit(&mut chooser, &mut rejected_id, A, forged),
        MagicOutcome::Rejected(CommandRejection::IllegalVariableDecision)
    ));
    assert_eq!(chooser.state(), &before);
    assert_eq!(chooser.pending_command_id(), Some(pending_id));
    assert_eq!(chooser.pending_variable_decision(), Some(choice));
    both(&chooser, "sparse X rejected");

    // Hill Giant's controller has one graveyard card: 4 + UUU = 7.
    // Crocodelf's controller has eight: 6 + UUU - 3 = 6.
    for (x, target_oracle, amount) in [(4_i64, FOUR, 7_i64), (6, SIX, 6)] {
        let mut branch = root(&chooser, A).expect("independent X branch");
        let mut next = branch.pending_command_id().unwrap().0;
        let variable = branch.pending_variable_decision().unwrap();
        let command = variable.choose_x(x.into()).expect("offered X");
        let outcome = issued(&mut branch, &mut next, A, &command);
        assert!(
            matches!(outcome, MagicOutcome::Suspended(_)),
            "target decision: {outcome:?}"
        );
        both(&branch, "sparse target decision");
        branch = root(&branch, A).expect("independent target chooser root");
        next = branch.pending_command_id().unwrap().0;
        let target = object_in(&branch, None, ZoneKind::Battlefield, target_oracle);
        let other_oracle = if x == 4 { SIX } else { FOUR };
        let other = object_in(&branch, None, ZoneKind::Battlefield, other_oracle);
        let targets = branch.pending_target_decision().expect("target decision");
        assert_eq!(targets.authority, A);
        assert!(targets.choose_single(Target::Object(other)).is_none());
        let command = targets
            .choose_single(Target::Object(target))
            .expect("matching target");
        let outcome = issued(&mut branch, &mut next, A, &command);
        assert!(
            matches!(outcome, MagicOutcome::SuspendedPayment(_)),
            "payment decision: {outcome:?}"
        );
        both(&branch, "sparse payment decision");
        branch = root(&branch, A).expect("independent payment root");
        let payment = branch.pending_payment().expect("payment decision");
        assert_eq!(payment.authority, A);
        let command_id = branch.pending_command_id().expect("payment command");
        assert!(matches!(
            issued_payment(&mut branch, &payment, command_id),
            MagicOutcome::Committed(_)
        ));
        assert_eq!(total_spent(&branch), amount);
        both(&branch, "sparse spell on stack");

        for viewer in [A, B] {
            let mut resolved = root(&branch, viewer).expect("independent spell root");
            assert_eq!(total_spent(&resolved), amount);
            let mut next = 10_000 + u64::from(viewer.0) * 100;
            resolve(&mut resolved, &mut next);
            object_in(&resolved, Some(A), ZoneKind::Graveyard, DOMINATION);
            let target = object_in(&resolved, None, ZoneKind::Battlefield, target_oracle);
            assert_eq!(
                resolved.current_characteristics(target).unwrap().controller,
                Some(A)
            );
            assert_eq!(region(&resolved, B, ZoneKind::Graveyard).len(), 8);
            both(&resolved, "sparse control resolved");
        }
    }
}
