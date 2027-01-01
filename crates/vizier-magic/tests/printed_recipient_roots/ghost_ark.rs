//! The grant is made when the crew trigger resolves.
use crate::common;
use crate::graveyard_grants::{
    A, B, BEAR, MEMNITE, SWAMP, activate, fixture, next_main, pay, resolve, views,
};
use crate::knight::{object_in, root};
use vizier_magic_wire::state::ZoneKind::{Battlefield, Exile, Graveyard};
use vizier_magic_wire::{MagicEngine, MagicOutcome};

const ARK: &str = "bb1b4786-3804-486b-9fd9-85848d24d362";
const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";

fn grant(game: &MagicEngine, oracle: &str) -> Option<u32> {
    let card = object_in(game, Some(A), Graveyard, oracle);
    game.effective_granted_activation_ordinal(card, card, 1)
}

#[test]
fn crew_grants_linked_unearth_to_a_snapshot() {
    let mut rows = vec![
        (ARK, A, Battlefield),
        (BEAR, A, Battlefield),
        (BEAR, A, Graveyard),
        (MEMNITE, A, Graveyard),
        (THOPTER, A, Graveyard),
        (MEMNITE, B, Graveyard),
    ];
    rows.extend(std::iter::repeat_n((SWAMP, A, Battlefield), 3));
    let (mut game, mut id) = fixture(include_str!("ghost_ark.jsonl"), rows);
    let ark = object_in(&game, None, Battlefield, ARK);
    let crew = common::issued(&mut game, &mut id, A, &activate(ark, 2));
    assert!(matches!(crew, MagicOutcome::SuspendedPayment(_)));
    pay(&mut game, &mut id, 1);
    resolve(&mut game, &mut id);
    assert_eq!(grant(&game, MEMNITE), None);
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).unwrap();
        let mut step = id;
        let other = object_in(&branch, Some(B), Graveyard, MEMNITE);
        assert_eq!(
            branch.effective_granted_activation_ordinal(other, other, 1),
            None
        );
        assert_eq!(grant(&branch, BEAR), None);
        assert!(grant(&branch, THOPTER).is_some());
        let card = object_in(&branch, Some(A), Graveyard, MEMNITE);
        let command = activate(card, grant(&branch, MEMNITE).unwrap());
        let outcome = common::issued(&mut branch, &mut step, A, &command);
        assert!(matches!(outcome, MagicOutcome::SuspendedPayment(_)));
        views(&branch);
        pay(&mut branch, &mut step, 0);
        resolve(&mut branch, &mut step);
        let returned = object_in(&branch, None, Battlefield, MEMNITE);
        assert_ne!(returned, card);
        assert!(grant(&branch, THOPTER).is_some());
        let haste = branch
            .card_pack()
            .catalog()
            .registries
            .keywords
            .id_for("Haste")
            .unwrap();
        assert!(
            branch
                .current_characteristics(returned)
                .unwrap()
                .keywords
                .contains(&haste)
        );
        next_main(&mut branch, &mut step, A);
        assert_eq!(grant(&branch, THOPTER), None);
        object_in(&branch, None, Exile, MEMNITE);
        views(&branch);
    }
}
