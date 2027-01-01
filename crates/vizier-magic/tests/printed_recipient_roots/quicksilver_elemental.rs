//! Self grant and the source’s own blue mana permission.
use crate::common::{advance_quietly, issued};
use crate::knight::{cast_target, object_in, resolve, root};
use crate::snapshot_activations::{
    A, B, BEAR, ISLAND, activation, battlefield, committed, granted, power, pump,
    reject_swapped_permission, select, setup,
};
use vizier_magic_wire::MagicOutcome;
use vizier_magic_wire::state::ZoneKind::{Battlefield, Graveyard, Hand};

const SOURCE: &str = include_str!("quicksilver_elemental.jsonl");
const ELEMENTAL: &str = "c88e3aff-c539-4e8b-8ee1-a43b3d0962b4";
const WHELP: &str = "8422f1e0-00ca-4ffb-a6b2-e2c9f96d7f23";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";

#[test]
fn elemental_keeps_the_activation_after_the_donor_leaves() {
    let (mut game, mut id) = setup(
        SOURCE,
        &[
            (ELEMENTAL, A, Battlefield),
            (WHELP, B, Battlefield),
            (BEAR, A, Battlefield),
            (ISLAND, A, Battlefield),
            (ISLAND, A, Battlefield),
            (MOUNTAIN, A, Battlefield),
            (BOLT, A, Hand),
        ],
    );
    let holder = battlefield(&game, ELEMENTAL);
    assert!(granted(&game, ELEMENTAL).is_none());
    let announcement = issued(&mut game, &mut id, A, &activation(holder, 0));
    assert!(matches!(&announcement, MagicOutcome::Suspended(_)));
    select(&mut game, &mut id, WHELP, ISLAND);
    reject_swapped_permission(&game, false);
    let donor = battlefield(&game, WHELP);
    let slot = granted(&game, ELEMENTAL).unwrap();
    let gained = game
        .effective_activated_ability_definition(holder, slot)
        .unwrap();
    let original = game.current_characteristics(donor).unwrap();
    assert!(original.abilities.contains(&gained.id));
    assert!(
        game.effective_granted_activation_ordinal(holder, holder, 2)
            .is_none()
    );
    assert!(granted(&game, BEAR).is_none());
    cast_target(&mut game, &mut id, A, BOLT, donor);
    resolve(&mut game, &mut id);
    assert_ne!(donor, object_in(&game, Some(B), Graveyard, WHELP));
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("donor departed");
        assert_eq!(granted(&copy, ELEMENTAL), Some(slot));
        let mut next = 1000;
        pump(&mut copy, &mut next, ELEMENTAL, 4);
    }
    pump(&mut game, &mut id, ELEMENTAL, 4);
    for _ in 0..48 {
        if game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .normal_turn_player
            == B
        {
            break;
        }
        committed(&advance_quietly(&mut game, &mut id));
    }
    for viewer in [A, B] {
        let copy = root(&game, viewer).expect("expiry");
        assert_eq!(power(&copy, ELEMENTAL), 3);
        assert!(granted(&copy, ELEMENTAL).is_none());
    }
}

#[test]
fn self_target_adds_one_distinct_instance_without_recursion() {
    let (mut game, mut id) = setup(
        SOURCE,
        &[
            (ELEMENTAL, A, Battlefield),
            (ISLAND, A, Battlefield),
            (ISLAND, A, Battlefield),
            (WHELP, B, Battlefield),
        ],
    );
    let holder = battlefield(&game, ELEMENTAL);
    let announcement = issued(&mut game, &mut id, A, &activation(holder, 0));
    assert!(matches!(&announcement, MagicOutcome::Suspended(_)));
    select(&mut game, &mut id, ELEMENTAL, ISLAND);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("self-grant");
        let source = battlefield(&copy, ELEMENTAL);
        let slot = granted(&copy, ELEMENTAL).unwrap();
        assert_ne!(slot, 0);
        assert!(
            copy.effective_granted_activation_ordinal(source, source, 2)
                .is_none()
        );
        let mut next = 1000;
        let outcome = issued(&mut copy, &mut next, A, &activation(source, slot));
        assert!(matches!(&outcome, MagicOutcome::Suspended(_)));
        select(&mut copy, &mut next, WHELP, ISLAND);
        assert!(
            copy.effective_granted_activation_ordinal(source, source, 2)
                .is_some()
        );
    }
}
