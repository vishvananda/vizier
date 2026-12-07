//! Target outcomes read from compiled programs, for cards whose direction
//! is plain and for cards whose direction depends on the position.
use super::simulation_target_outcome::{TargetOutcome, card_reads_size, card_target_outcomes};
use crate::CardPack;

fn pack() -> CardPack {
    CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/supported-playtest.vzc"
    )))
    .unwrap()
}

fn outcomes(pack: &CardPack, name: &str) -> Vec<Vec<TargetOutcome>> {
    card_target_outcomes(pack, pack.id_for_name(name).unwrap())
}

#[test]
fn harmful_and_helpful_targets_are_read_from_programs() {
    use TargetOutcome::{Either, Harms, Helps};
    let pack = pack();
    for (name, expected) in [
        ("Lightning Bolt", Harms),
        ("Terror", Harms),
        ("Icy Manipulator", Harms),
        ("Weakness", Harms),
        ("Control Magic", Harms),
        ("Giant Growth", Helps),
        ("Ancestral Recall", Helps),
        ("Celestial Sword", Either),
        ("Aggression", Either),
        ("Stream of Life", Helps),
        ("Unsummon", Either),
        ("Twiddle", Either),
    ] {
        assert_eq!(outcomes(&pack, name)[0], [expected], "{name}");
    }
}

/// Growing an opponent's creature is worth trying when a card cares about
/// size from below: Meekstone keeps it tapped. Dwarven Warriors' "power 2 or
/// less" only puts a grown creature out of its reach.
#[test]
fn cards_that_compare_size_are_found() {
    let pack = pack();
    assert!(card_reads_size(
        &pack,
        pack.id_for_name("Meekstone").unwrap()
    ));
    for name in [
        "Dwarven Warriors",
        "Grizzly Bears",
        "Lightning Bolt",
        "Giant Growth",
    ] {
        assert!(
            !card_reads_size(&pack, pack.id_for_name(name).unwrap()),
            "{name}"
        );
    }
}
