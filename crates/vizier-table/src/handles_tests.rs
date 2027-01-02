use super::*;

#[test]
fn a_departed_object_keeps_the_handle_of_who_saw_it() {
    let spell = ObjectId::from_parts(14, 1);
    let mut caster = ViewerStreamState::new(Some(SeatId(0)));
    let in_hand = caster.handle_for(caster.key_for(spell, ZoneKind::Hand, SeatId(0)));
    assert_eq!(caster.departed(spell), None, "a hand is not public");

    let on_stack = caster.handle_for(caster.key_for(spell, ZoneKind::Stack, SeatId(0)));
    assert_ne!(on_stack, in_hand);
    assert_eq!(caster.departed(spell), Some(on_stack));

    let known = caster.known();
    assert_eq!(caster.departed(ObjectId::from_parts(14, 2)), None);
    assert_eq!(caster.known(), known, "the question makes no handle");
    assert_eq!(ViewerStreamState::new(None).departed(spell), None);
}

#[test]
fn what_is_gone_keeps_its_last_handle() {
    let card = ObjectId::from_parts(3, 1);
    let owner = SeatId(0);
    let mut viewer = ViewerStreamState::new(Some(owner));
    let in_hand = viewer.handle_for(viewer.key_for(card, ZoneKind::Hand, owner));
    assert_eq!(viewer.last_handle(card, ZoneKind::Hand, owner), in_hand);

    let mut other = ViewerStreamState::new(Some(SeatId(1)));
    let gone = other.last_handle(card, ZoneKind::Hand, owner);
    assert_eq!(other.known(), 1, "the card never had a handle here");
    assert_eq!(other.last_handle(card, ZoneKind::Hand, owner), gone);
}
