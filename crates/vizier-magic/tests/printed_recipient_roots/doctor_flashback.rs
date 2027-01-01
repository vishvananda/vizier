//! CR 701.21, 603.12, 702.34. The attack and its reflexive trigger are separate.
use crate::flashback_support::*;
use vizier_magic_wire::MagicCommand;
use vizier_magic_wire::state::{
    DecisionValue,
    ZoneKind::{Battlefield, Graveyard, Stack},
};

const SOURCE: &str = include_str!("doctor_flashback.jsonl");
const DOCTOR: &str = "b3a03768-7676-4b33-a813-cc69dea77c4d";
const GREEN: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

#[test]
fn doctor_investigates_and_only_a_paid_attack_grants_flashback() {
    let mut game = puzzle(
        SOURCE,
        &[
            (DOCTOR, Battlefield, 0),
            (RED, Battlefield, 0),
            (GREEN, Battlefield, 0),
            (BLUE, Battlefield, 0),
            (BLUE, Battlefield, 0),
            (BOLT, Graveyard, 0),
        ],
    );
    let mut id = 1;
    roots(&game);
    assert_eq!(zone(&game, Stack).len(), 1);
    let before = zone(&game, Battlefield);
    passes(&mut game, &mut id);
    let clue = zone(&game, Battlefield)
        .into_iter()
        .find(|object| !before.contains(object))
        .unwrap();
    assert!(
        game.state()
            .active_flow_context()
            .unwrap()
            .object(clue)
            .unwrap()
            .is_token()
    );
    roots(&game);
    attack(&mut game, &mut id, DOCTOR);
    assert!(game.pending_target_decision().is_none());
    passes(&mut game, &mut id);
    let local = pending(&game);
    let offered = local.pending_value_decision().unwrap();
    assert!(offered.candidates.contains(&DecisionValue::Bool(false)));
    assert!(offered.candidates.contains(&DecisionValue::Bool(true)));
    let choice = game.pending_value_decision().unwrap();
    let answer = |yes| MagicCommand::ChooseValue {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        value: DecisionValue::Bool(yes),
    };
    let mut declined = game.clone();
    let mut declined_id = id;
    issue(&mut declined, &mut declined_id, A, &answer(false));
    assert!(declined.open_decision().is_none());
    assert!(zone(&declined, Stack).is_empty());
    assert!(zone(&declined, Battlefield).contains(&clue));
    roots(&declined);
    issue(&mut game, &mut id, A, &answer(true));
    // A single eligible public permanent needs no second object answer.
    assert!(!zone(&game, Battlefield).contains(&clue));
    grant(&mut game, &mut id, BOLT);
    for mut branch in roots(&game) {
        let mut next = id;
        cast_bolt(&mut branch, &mut next, 4);
    }
    cast_bolt(&mut game, &mut id, 4);
    unblocked(&mut game, &mut id);
    assert_eq!(life(&game), 13);
}
