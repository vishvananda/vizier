//! The adapter wire-round-trips both recipients and executes independent roots.
use crate::ExecutionPath;
use crate::player_view_retained_cost_tests::compare_cases;

pub(crate) fn disturb_casting_and_replacements_agree_through_player_view() {
    compare_cases(&[
        ("foundation/02-casting/disturb-transformed", 0),
        ("foundation/02-casting/disturb-front-hand", 0),
        ("foundation/02-casting/disturb-countered", 0),
        ("foundation/02-casting/disturb-dies", 0),
        ("foundation/02-casting/disturb-return-resets", 0),
        ("foundation/02-casting/source-graveyard-exile-cost", 0),
        ("foundation/02-casting/source-graveyard-exile-near-miss", 0),
    ]);
}

pub(crate) fn disturb_aura_agrees_through_player_view() {
    compare_cases(&[("foundation/02-casting/disturb-aura", 0)]);
}

#[test]
fn hypothetical_disturb_without_a_back_replacement_goes_to_the_graveyard() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "disturb-without-back-replacement",
        include_bytes!("testdata/source-graveyard-exile-near-miss-hypothetical.mtg"),
        include_str!("testdata/source-graveyard-exile-near-miss-hypothetical.check"),
    )]);
}

#[test]
fn source_only_graveyard_replacement_from_hand_and_library_remains_exact_private_coverage() {
    // The pinned 2026-08-22 Oracle scan found this source-only exile text only
    // on transform back faces. Keep these front-face hand/library proofs exact
    // and private instead of treating those backs or global replacements as
    // equivalent printed evidence.
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "source-only graveyard replacement from hand",
            include_bytes!("testdata/source-graveyard-exile-original/hand.mtg"),
            include_str!("testdata/source-graveyard-exile-original/hand.check"),
        ),
        (
            "source-only graveyard replacement from library",
            include_bytes!("testdata/source-graveyard-exile-original/library.mtg"),
            include_str!("testdata/source-graveyard-exile-original/library.check"),
        ),
    ]);
}

#[test]
fn hypothetical_disturb_costs_and_back_timing_agree_through_player_view() {
    const CASES: [(&str, &[u8], &str); 4] = [
        (
            "zero",
            include_bytes!("testdata/disturb-zero.mtg"),
            include_str!("testdata/disturb-zero.check"),
        ),
        (
            "hybrid",
            include_bytes!("testdata/disturb-hybrid.mtg"),
            include_str!("testdata/disturb-hybrid.check"),
        ),
        (
            "flash",
            include_bytes!("testdata/disturb-flash.mtg"),
            include_str!("testdata/disturb-flash.check"),
        ),
        (
            "variable",
            include_bytes!("testdata/disturb-variable.mtg"),
            include_str!("testdata/disturb-variable.check"),
        ),
    ];
    let sources = CASES.map(|(_, source, _)| source);
    let mut run =
        crate::adapter::fixture_session_for_sources(&sources).expect("compile Disturb fixtures");
    for (name, source, check) in CASES {
        let native = run(source, name, ExecutionPath::Native);
        let recipient = run(source, name, ExecutionPath::PlayerView);
        let observation = std::str::from_utf8(&native.output).expect("UTF-8 observation");
        assert_eq!(native.code, 0, "{name}: {observation}");
        assert_eq!(
            recipient.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(native.output, recipient.output, "{name}: boundary parity");
        for fact in check.lines().map(str::trim).filter(|line| !line.is_empty()) {
            assert!(
                observation.lines().any(|line| line == fact),
                "{name}: missing {fact}\n{observation}"
            );
        }
    }
}

pub(crate) fn disturb_rejections_agree_through_player_view() {
    compare_cases(&[
        ("foundation/02-casting/disturb-near-miss", 1),
        ("foundation/02-casting/disturb-wrong-owner", 1),
        ("foundation/02-casting/disturb-underpaid", 1),
        ("foundation/02-casting/disturb-hand-back-denied", 1),
        ("foundation/02-casting/disturb-front-graveyard-denied", 1),
        ("foundation/02-casting/disturb-sorcery-timing", 1),
    ]);
}

#[test]
fn concurrent_disturb_replacements_stay_on_their_current_incarnation() {
    crate::aura_corpus_review_tests::disturbed_aura_draws_for_host_controller_and_exiles_when_countered();

    compare_cases(&[("foundation/02-casting/disturb-concurrent-incarnations", 0)]);
}

#[test]
fn adapt_resolutions_refuse_a_returned_source_and_preserve_other_instances() {
    compare_cases(&[("foundation/adapt/concurrent_incarnations", 0)]);
}
