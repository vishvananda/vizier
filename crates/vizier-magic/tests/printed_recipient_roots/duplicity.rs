//! CR 118.12, 406.3, 603.10, 607.2a. The link survives a change of controller.
use crate::exile_payment::{A, B, FOREST, ISLAND, advance, offer, roots, setup};
use crate::{common, knight};
use vizier_magic_wire::MagicOutcome;
use vizier_magic_wire::state::{PhaseKind, StepKind, ZoneKind};

const SOURCE: &str = include_str!("duplicity.jsonl");
const DUPLICITY: &str = "01072a45-ab1c-4d19-b493-76cf4aae351e";
const STEAL: &str = "567a3fa7-5ca9-4812-b81d-4953c401c83d";

#[test]
fn entry_discard_and_paid_hand_keep_separate_identities() {
    let (mut game, mut id) = setup(SOURCE, DUPLICITY, 3, None);
    knight::resolve(&mut game, &mut id);
    roots(&game, 5);
    advance(
        &mut game,
        &mut id,
        A,
        PhaseKind::Ending,
        Some(StepKind::End),
    );
    assert!(matches!(
        common::pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let outcome = common::pass(&mut game, &mut id);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
        ),
        "{outcome:?}"
    );
    let choice = game
        .pending_object_choice_decision()
        .expect("end step discard");
    let card = knight::object_in(&game, Some(A), ZoneKind::Hand, FOREST);
    id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        common::issued(&mut game, &mut id, A, &choice.choose(card).unwrap()),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(common::region(&game, A, ZoneKind::Graveyard).len(), 1);
    offer(&mut game, &mut id, 5, 2);
    knight::object_in(&game, Some(A), ZoneKind::Hand, ISLAND);
}

#[test]
fn control_loss_releases_the_old_controllers_cards() {
    let (mut game, mut id) = setup(SOURCE, DUPLICITY, 0, Some(STEAL));
    knight::resolve(&mut game, &mut id);
    advance(&mut game, &mut id, B, PhaseKind::PrecombatMain, None);
    roots(&game, 5);
    for viewer in [A, B] {
        let mut copy = knight::root(&game, viewer).unwrap();
        let mut next = 100;
        let target = knight::object_in(&copy, None, ZoneKind::Battlefield, DUPLICITY);
        knight::cast_target(&mut copy, &mut next, B, STEAL, target);
        knight::resolve(&mut copy, &mut next);
        roots(&copy, 5);
        knight::resolve(&mut copy, &mut next);
        roots(&copy, 0);
        assert_eq!(common::region(&copy, A, ZoneKind::Graveyard).len(), 5);
        assert!(common::region(&copy, B, ZoneKind::Graveyard).is_empty());
    }
    offer(&mut game, &mut id, 5, 0);
}
