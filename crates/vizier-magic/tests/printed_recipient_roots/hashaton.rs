//! A copy of a discarded artifact creature keeps both card types.
use crate::common::{issued_payment, pass};
use crate::discard_observation::{A, B, both, discard};
use crate::knight::{object_in, root};
use vizier_content_magic::ManaColor;
use vizier_magic_wire::state::{ObjectRole, ZoneKind};
use vizier_magic_wire::{MagicEngine, MagicOutcome};

const OBSERVER: &str = "db266661-f783-4907-9e52-6963eec05431";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";

fn check_copy(game: &MagicEngine) {
    let original = object_in(game, Some(B), ZoneKind::Graveyard, THOPTER);
    let card = game.current_characteristics(original).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    let mut tokens = flow.objects().filter(|(_, row)| row.is_token());
    let (id, row) = tokens.next().expect("one token");
    assert!(tokens.next().is_none());
    assert!(matches!(&row.role, ObjectRole::Permanent(state) if state.tapped));
    let copy = game.current_characteristics(id).unwrap();
    assert_eq!(copy.controller, Some(B));
    assert_eq!(copy.name, card.name);
    assert_eq!(copy.type_line.card_types, card.type_line.card_types);
    assert_eq!(copy.abilities, card.abilities);
    assert_eq!(copy.keywords, card.keywords);
    assert_eq!(copy.power.unwrap().get(), 4);
    assert_eq!(copy.toughness.unwrap().get(), 4);
    assert!(copy.colors.contains(ManaColor::Black));
    let types = &game.card_pack().catalog().registries.subtypes;
    assert_eq!(copy.type_line.subtypes.len(), 1);
    assert_eq!(
        types.get(copy.type_line.subtypes[0]).unwrap().external_id,
        "Zombie"
    );
}

fn pay(game: &mut MagicEngine) {
    let payment = game.pending_payment().expect("optional mana payment");
    assert_eq!(payment.authority, B);
    let command = game.pending_command_id().unwrap();
    let outcome = issued_payment(game, &payment, command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)));
    check_copy(game);
}

#[test]
fn discarded_creature_copy_survives_recipient_payment() {
    let (mut game, mut id) = discard(
        include_str!("hashaton.jsonl"),
        THOPTER,
        &[OBSERVER, ISLAND, ISLAND, ISLAND],
    );
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = id;
        let first = pass(&mut copy, &mut next);
        assert!(matches!(first, MagicOutcome::Committed(_)));
        let second = pass(&mut copy, &mut next);
        assert!(matches!(second, MagicOutcome::SuspendedPayment(_)));
        pay(&mut copy);
    }
    let first = pass(&mut game, &mut id);
    assert!(matches!(first, MagicOutcome::Committed(_)));
    let second = pass(&mut game, &mut id);
    assert!(matches!(second, MagicOutcome::SuspendedPayment(_)));
    both(&game, "optional payment");
    let mut payer = root(&game, B).unwrap();
    pay(&mut payer);
    pay(&mut game);
    for viewer in [A, B] {
        check_copy(&root(&game, viewer).unwrap());
    }
}
