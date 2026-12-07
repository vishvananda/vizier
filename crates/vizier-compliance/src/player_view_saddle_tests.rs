//! Both recipients execute the same Oracle fixtures through serialized views,
//! issued payment handles and independent recipient roots.
use crate::player_view_retained_cost_tests::compare_cases;

pub(crate) fn saddle_payments_designation_and_attack_agree_through_player_view() {
    compare_cases(&[
        ("foundation/saddle-combined-power", 0),
        ("foundation/saddle-single-power", 0),
        ("foundation/saddle-repeat", 0),
        ("foundation/saddle-unsaddled-attack", 0),
        ("foundation/saddle-insufficient-power", 1),
        ("foundation/saddle-reject-source", 1),
        ("foundation/saddle-reject-tapped", 1),
        ("foundation/saddle-reject-foreign", 1),
        ("foundation/saddle-reject-noncreature", 1),
        ("foundation/saddle-reject-timing", 1),
        ("foundation/saddle-reject-stack", 1),
        ("foundation/saddle-cleanup", 0),
        ("foundation/saddle-zone-reset", 0),
        ("foundation/saddle-departed-resolution", 0),
        ("foundation/saddle-attack-capture", 0),
    ]);
}

#[path = "player_view_saddle_root_tests.rs"]
pub(crate) mod roots;

pub(crate) fn gilded_ghoda_oracle_behavior_agrees_through_player_view() {
    compare_cases(&[("sets/DFT/gilded-ghoda", 0)]);
}

#[test]
fn shrouded_helper_can_pay_saddle_on_both_boundaries() {
    compare_cases(&[("foundation/saddle-shrouded-helper", 0)]);
}

#[test]
fn hypothetical_saddle_zero_attacks_without_a_helper() {
    let source = include_bytes!("testdata/saddle-zero-power.mtg");
    let check = include_str!("testdata/saddle-zero-power.check");
    let mut run = crate::adapter::fixture_session_for_sources(&[source]).unwrap();
    let native = run(source, "Saddle zero", crate::ExecutionPath::Native);
    let recipient = run(source, "Saddle zero", crate::ExecutionPath::PlayerView);
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    assert_eq!(
        recipient.code,
        0,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(native.output, recipient.output);
    let observed = String::from_utf8(native.output).unwrap();
    for fact in check.lines() {
        assert!(
            observed.lines().any(|line| line == fact),
            "missing {fact}: {observed}"
        );
    }
}
