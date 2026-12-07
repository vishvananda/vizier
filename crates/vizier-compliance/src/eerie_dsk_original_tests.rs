//! Historical Eerie proofs whose hypothetical Room actions have no printed analogue.

#[test]
fn original_dsk_eerie_fixtures_agree_through_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "original Balemurk Leech",
            include_bytes!("testdata/eerie-dsk-original/balemurk-leech.mtg"),
            include_str!("testdata/eerie-dsk-original/balemurk-leech.check"),
        ),
        (
            "original Erratic Apparition",
            include_bytes!("testdata/eerie-dsk-original/erratic-apparition.mtg"),
            include_str!("testdata/eerie-dsk-original/erratic-apparition.check"),
        ),
        (
            "original Entity Tracker",
            include_bytes!("testdata/eerie-dsk-original/entity-tracker.mtg"),
            include_str!("testdata/eerie-dsk-original/entity-tracker.check"),
        ),
        (
            "original Optimistic Scavenger",
            include_bytes!("testdata/eerie-dsk-original/optimistic-scavenger.mtg"),
            include_str!("testdata/eerie-dsk-original/optimistic-scavenger.check"),
        ),
        (
            "original Scrabbling Skullcrab",
            include_bytes!("testdata/eerie-dsk-original/scrabbling-skullcrab.mtg"),
            include_str!("testdata/eerie-dsk-original/scrabbling-skullcrab.check"),
        ),
        (
            "original Skullsnap Nuisance",
            include_bytes!("testdata/eerie-dsk-original/skullsnap-nuisance.mtg"),
            include_str!("testdata/eerie-dsk-original/skullsnap-nuisance.check"),
        ),
    ]);
}
