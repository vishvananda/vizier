use super::chosen_token::{A, Artifact, B, DESTROY, main_phase, resolve_tokens};
use super::common::pass;
use super::knight::{cast_target, object_in, resolve, root};
use vizier_content_magic::ManaColor;
use vizier_magic_wire::MagicOutcome;
use vizier_magic_wire::state::ZoneKind;

const LAB: Artifact = Artifact {
    source: include_str!("volraths_laboratory.jsonl"),
    oracle: "f2a6e26c-6bd6-4fca-ba9f-d52d01fc03ef",
    ordinal: 1,
    x: None,
};
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const STEAL: &str = "cd8ae9f2-edac-473a-8846-c08219e617c3";
const RETURN: &str = "dc4a4996-108a-4aac-850f-2d9f76403446";

#[test]
fn the_new_controller_uses_the_original_pair_again() {
    let mut extras = vec![(STEAL, B, ZoneKind::Hand)];
    extras.extend(std::iter::repeat_n((ISLAND, B, ZoneKind::Battlefield), 9));
    let (mut game, mut id) = LAB.game(&extras);
    LAB.cast(&mut game, &mut id, 3, "Zombie");
    main_phase(&mut game, &mut id, B);
    let target = LAB.object(&game);
    cast_target(&mut game, &mut id, B, STEAL, target);
    resolve(&mut game, &mut id);
    let zombie = (B, "Zombie", ManaColor::Black, 2);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("stolen artifact");
        let mut next = 2;
        LAB.activate(&mut copy, &mut next, B);
        resolve_tokens(&mut copy, &mut next, &[zombie]);
    }
    LAB.activate(&mut game, &mut id, B);
    resolve_tokens(&mut game, &mut id, &[zombie]);
    main_phase(&mut game, &mut id, A);
    main_phase(&mut game, &mut id, B);
    LAB.activate(&mut game, &mut id, B);
    resolve_tokens(&mut game, &mut id, &[zombie, zombie]);
}

#[test]
fn an_activation_retains_both_choices_after_destruction() {
    let (mut game, mut id) = LAB.game(&[(DESTROY, A, ZoneKind::Hand)]);
    LAB.cast(&mut game, &mut id, 4, "Dragon");
    LAB.activate(&mut game, &mut id, A);
    let target = LAB.object(&game);
    cast_target(&mut game, &mut id, A, DESTROY, target);
    resolve(&mut game, &mut id);
    object_in(&game, Some(A), ZoneKind::Graveyard, LAB.oracle);
    resolve_tokens(&mut game, &mut id, &[(A, "Dragon", ManaColor::Red, 2)]);
}

#[test]
fn the_returned_card_makes_a_fresh_pair() {
    let (mut game, mut id) = LAB.game(&[
        (RETURN, B, ZoneKind::Hand),
        (ISLAND, B, ZoneKind::Battlefield),
        (ISLAND, B, ZoneKind::Battlefield),
    ]);
    LAB.cast(&mut game, &mut id, 1, "Bird");
    LAB.activate(&mut game, &mut id, A);
    let old = LAB.object(&game);
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    cast_target(&mut game, &mut id, B, RETURN, old);
    resolve(&mut game, &mut id);
    let bird = (A, "Bird", ManaColor::White, 2);
    resolve_tokens(&mut game, &mut id, &[bird]);
    main_phase(&mut game, &mut id, B);
    main_phase(&mut game, &mut id, A);
    LAB.cast(&mut game, &mut id, 5, "Elf");
    assert_ne!(LAB.object(&game), old);
    LAB.activate(&mut game, &mut id, A);
    resolve_tokens(&mut game, &mut id, &[bird, (A, "Elf", ManaColor::Green, 2)]);
}
