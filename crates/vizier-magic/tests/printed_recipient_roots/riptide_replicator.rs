use super::chosen_token::{A, Artifact, B, DESTROY, charge, main_phase, resolve_tokens, tokens};
use super::common::pass;
use super::knight::{cast_target, resolve, root};
use vizier_content_magic::ManaColor;
use vizier_magic_wire::MagicOutcome;
use vizier_magic_wire::state::{CardSubstrate, MagicEventKind, ZoneKind};

const REPLICATOR: Artifact = Artifact {
    source: include_str!("riptide_replicator.jsonl"),
    oracle: "f526ce8a-27f5-4785-aed3-944b080c9c1a",
    ordinal: 2,
    x: Some(2),
};
const CORE: &str = "66e37011-f3d2-41ed-8e09-7bba9464e8c3";

#[test]
fn the_counter_read_is_current_until_creation_and_then_fixed() {
    let (mut game, mut id) = REPLICATOR.game(&[(CORE, A, ZoneKind::Battlefield)]);
    REPLICATOR.cast(&mut game, &mut id, 2, "Merfolk");
    REPLICATOR.activate(&mut game, &mut id, A);
    let target = REPLICATOR.object(&game);
    charge(&mut game, &mut id, target, CORE);
    let first = (A, "Merfolk", ManaColor::Blue, 3);
    resolve_tokens(&mut game, &mut id, &[first]);
    main_phase(&mut game, &mut id, B);
    main_phase(&mut game, &mut id, A);
    charge(&mut game, &mut id, target, CORE);
    REPLICATOR.activate(&mut game, &mut id, A);
    resolve_tokens(
        &mut game,
        &mut id,
        &[first, (A, "Merfolk", ManaColor::Blue, 4)],
    );
}

#[test]
fn a_departed_source_keeps_its_final_charge_count_and_both_choices() {
    let (mut game, mut id) = REPLICATOR.game(&[
        (CORE, A, ZoneKind::Battlefield),
        (DESTROY, A, ZoneKind::Hand),
    ]);
    REPLICATOR.cast(&mut game, &mut id, 5, "Bear");
    REPLICATOR.activate(&mut game, &mut id, A);
    let target = REPLICATOR.object(&game);
    charge(&mut game, &mut id, target, CORE);
    cast_target(&mut game, &mut id, A, DESTROY, target);
    resolve(&mut game, &mut id);
    resolve_tokens(&mut game, &mut id, &[(A, "Bear", ManaColor::Green, 3)]);
}

#[test]
fn zero_creates_a_token_before_state_based_actions_remove_it() {
    let artifact = Artifact {
        x: Some(0),
        ..REPLICATOR
    };
    let (mut game, mut id) = artifact.game(&[]);
    artifact.cast(&mut game, &mut id, 4, "Goblin");
    artifact.activate(&mut game, &mut id, A);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = 2;
        assert!(matches!(
            pass(&mut copy, &mut next),
            MagicOutcome::Committed(_)
        ));
        let MagicOutcome::Committed(batch) = pass(&mut copy, &mut next) else {
            panic!("expected token resolution");
        };
        assert!(batch.events.iter().any(|event| {
            let MagicEventKind::ObjectCreated { object, .. } = &event.kind else {
                return false;
            };
            matches!(
                object.representation.card_like().map(|card| &card.substrate),
                Some(CardSubstrate::Token { creation_x: Some(size), .. }) if size.x == 0
            )
        }));
        assert!(tokens(&copy).is_empty());
    }
    resolve_tokens(&mut game, &mut id, &[]);
}
