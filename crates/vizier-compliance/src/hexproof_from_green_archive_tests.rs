//! Preserve the unprinted green-qualified hexproof targeting probe.

#[test]
fn hypothetical_hexproof_from_green_rejects_an_opposing_green_spell() {
    let source = include_bytes!("testdata/hexproof-from-green-migration-original.mtg").as_slice();
    let checks = include_str!("testdata/hexproof-from-green-migration-original.check");
    assert_eq!(checks.trim(), "illegal;");
    let mut run = crate::adapter::fixture_session_for_sources(&[source])
        .expect("focused private hexproof compiler");
    let native = run(source, "hexproof-from-green", crate::ExecutionPath::Native);
    let recipient = run(
        source,
        "hexproof-from-green",
        crate::ExecutionPath::PlayerView,
    );
    assert_eq!(native.code, 1);
    assert_eq!(
        String::from_utf8_lossy(&native.output).trim(),
        "no_legal_targets"
    );
    assert_eq!(recipient.code, 1);
    let diagnostic = String::from_utf8_lossy(&recipient.output);
    assert!(
        diagnostic.contains("InvalidAction") && diagnostic.contains("CastSpell"),
        "{diagnostic}"
    );
}
