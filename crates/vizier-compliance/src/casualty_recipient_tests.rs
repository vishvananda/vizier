//! Paid casualty witnesses remain public on the original and its spell copy.
#[test]
fn casualty_paid_spell_copy_roundtrips_both_recipients() {
    crate::casualty_variable_recipient_tests::variable_casualty_proofs_agree_through_both_recipients();
    crate::craft_activated_foundation_tests::granted_ability_instances_and_stack_copy_match();
    crate::mana_freeze_lock_packet_tests::nuisance_can_decline_casualty_and_rejects_insufficient_power();

    let maestro = include_bytes!("../../../compliance/cases/sets/SNC/join-the-maestros.mtg");
    let mut session = crate::adapter::fixture_session_for_sources(&[maestro]).unwrap();
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let paths = ["paid-one", "new-target", "unpaid", "current-power"]
        .map(|name| format!("compliance/cases/foundation/02-casting/casualty-{name}.mtg"));
    for path in paths
        .into_iter()
        .chain(["compliance/cases/sets/SNC/join-the-maestros.mtg".to_owned()])
    {
        let bytes = std::fs::read(root.join(&path)).unwrap();
        let native = session(&bytes, &path, crate::ExecutionPath::Native);
        assert_eq!(
            native.code,
            0,
            "{path}: {}",
            String::from_utf8_lossy(&native.output)
        );
        let recipient = session(&bytes, &path, crate::ExecutionPath::PlayerView);
        assert_eq!(
            recipient.code,
            0,
            "{path}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(recipient.output, native.output, "{path}");
    }
}
