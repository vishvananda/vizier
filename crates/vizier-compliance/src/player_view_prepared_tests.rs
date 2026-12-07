//! Prepared uses the public linked copy through the ordinary recipient dispatcher.
use crate::player_view_retained_cost_tests::compare_cases;

#[test]
fn prepared_creation_and_casting_agree_through_player_view() {
    crate::player_view_suspect_tests::suspect_foundations_and_exemplars_agree_through_player_view();
    compare_cases(&[
        ("foundation/05-effects/prepared-source-and-cast", 0),
        ("foundation/05-effects/prepared-target-and-cast", 0),
        ("foundation/05-effects/prepared-entry", 0),
        ("foundation/05-effects/prepared-entry-trigger", 0),
    ]);
}

#[test]
fn hypothetical_spell_prepares_a_target_through_both_boundaries() {
    let source = include_bytes!("testdata/prepared-spell-and-cast.mtg");
    let check = include_str!("testdata/prepared-spell-and-cast.check");
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_slice()]).unwrap();
    let native = run(
        source,
        "spell prepares a target",
        crate::ExecutionPath::Native,
    );
    let recipient = run(
        source,
        "spell prepares a target",
        crate::ExecutionPath::PlayerView,
    );
    let output = String::from_utf8_lossy(&native.output);
    assert_eq!(native.code, 0, "{output}");
    assert_eq!(
        recipient.code,
        0,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(recipient.output, native.output);
    for fact in check.lines().skip(1) {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}: {output}"
        );
    }
}

#[test]
fn prepared_control_repetition_and_cleanup_agree_through_player_view() {
    crate::annihilator_foundation_tests::opponent_groups_decline_reject_and_expire();
    compare_cases(&[
        ("foundation/05-effects/prepared-control-change", 0),
        ("foundation/05-effects/prepared-repeat", 0),
        ("foundation/05-effects/prepared-attack-trigger", 0),
        ("foundation/05-effects/prepared-zone-cleanup", 1),
        ("foundation/05-effects/prepared-ordinary-near-miss", 1),
        ("sets/SOS/skycoach-waypoint", 0),
    ]);
}

#[path = "player_view_prepared_root_tests.rs"]
mod roots;
