//! Exercise monarchy through the native and issued recipient command paths.
use crate::ExecutionPath;

pub(crate) fn assert_case(case: &str) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let path = root.join(format!("compliance/cases/foundation/monarch/{case}"));
    let source = std::fs::read(path.with_extension("mtg")).unwrap();
    let mut session = crate::adapter::fixture_session_for_sources(&[source.as_slice()]).unwrap();
    let expected = std::fs::read_to_string(path.with_extension("check")).unwrap();
    let native = session(&source, case, ExecutionPath::Native);
    let output = String::from_utf8(native.output).unwrap();
    assert_eq!(native.code, 0, "{case}: {output}");
    for line in expected
        .lines()
        .filter(|line| !line.is_empty() && *line != "legal;")
    {
        assert!(
            output.lines().any(|observed| observed == line),
            "{case}: missing {line}\n{output}"
        );
    }
    let recipient = session(&source, case, ExecutionPath::PlayerView);
    assert_eq!(
        recipient.code,
        0,
        "{case}: {}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(
        String::from_utf8(recipient.output).unwrap(),
        output,
        "{case}"
    );
}

pub(crate) fn entry_draw_agrees_through_player_view() {
    assert_case("entry-draw");
}

pub(crate) fn unrelated_entry_agrees_through_player_view() {
    assert_case("unrelated-entry");
}

pub(crate) fn repeated_entry_agrees_through_player_view() {
    assert_case("repeated-entry");
}

pub(crate) fn source_departure_agrees_through_player_view() {
    assert_case("source-departure");
}

pub(crate) fn artifact_entry_agrees_through_player_view() {
    assert_case("artifact-entry");
}

pub(crate) fn noncombat_damage_agrees_through_player_view() {
    assert_case("noncombat-damage");
}

pub(crate) fn combat_transfer_agrees_through_player_view() {
    assert_case("combat-transfer");
}

pub(crate) fn entry_transfer_agrees_through_player_view() {
    assert_case("entry-transfer");
}

pub(crate) fn entry_histories() {
    crate::monarch_enchantment_tests::enchantment_entry_histories();
    entry_draw_agrees_through_player_view();
    unrelated_entry_agrees_through_player_view();
}

pub(crate) fn damage_transfer() {
    combat_transfer_agrees_through_player_view();
    noncombat_damage_agrees_through_player_view();
    assert_case("combat-controller-changes");
    assert_case("combat-controller-changes-then-leaves");
}

pub(crate) fn source_entries() {
    crate::monarch_enchantment_tests::enchantment_source_departure();
    source_departure_agrees_through_player_view();
    artifact_entry_agrees_through_player_view();
}

pub(crate) fn repeated_acquisition() {
    crate::monarch_enchantment_tests::enchantment_repeated_acquisition();
    repeated_entry_agrees_through_player_view();
    entry_transfer_agrees_through_player_view();
}
