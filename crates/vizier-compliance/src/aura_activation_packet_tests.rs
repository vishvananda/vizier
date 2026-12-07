//! The same Oracle overlays bind native and independent recipient actions.
fn compare(names: &[&str]) {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/05-effects"
    ));
    let cases = names
        .iter()
        .map(|name| {
            let path = root.join(format!("aura-packet-{name}.mtg"));
            let source = std::fs::read(&path).expect("fixture");
            (path, source)
        })
        .collect::<Vec<_>>();
    let sources = cases
        .iter()
        .map(|(_, source)| source.as_slice())
        .collect::<Vec<_>>();
    let mut session =
        crate::adapter::fixture_session_for_sources(&sources).expect("fixture session");
    for (path, bytes) in cases {
        let relative = path.to_str().expect("fixture path");
        let native = session(&bytes, relative, crate::ExecutionPath::Native);
        let recipient = session(&bytes, relative, crate::ExecutionPath::PlayerView);
        let expected = std::fs::read_to_string(path.with_extension("check")).expect("expectation");
        let code = u8::from(expected.starts_with("illegal;"));
        assert_eq!(
            native.code,
            code,
            "{relative}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            code,
            "{relative}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        if code == 0 {
            assert_eq!(recipient.output, native.output, "{relative}");
        }
    }
}
pub(crate) fn tap_attachment_costs_and_paid_exclusion_agree() {
    compare(&[
        "veteran-s-voice",
        "veteran-s-voice-rejects-self",
        "veteran-s-voice-rejects-tapped",
        "veteran-s-voice-rejects-opponent-enchant",
        "veteran-s-voice-reattachment-keeps-paid-exclusion",
        "veteran-s-voice-expires",
    ]);
}
pub(crate) fn attachment_color_and_activation_limits_agree() {
    compare(&[
        "nature-s-chosen",
        "nature-s-chosen-rejects-nonwhite",
        "nature-s-chosen-rejects-repeat",
    ]);
}
pub(crate) fn attachment_timing_target_domain_and_second_activation_limit_agree() {
    compare(&[
        "nature-s-chosen-rejects-other-turn",
        "nature-s-chosen-rejects-enchantment-target",
        "nature-s-chosen-rejects-repeat-second",
    ]);
}

pub(crate) fn attached_resolution_choices_and_departure_agree() {
    compare(&[
        "pemmin-s-aura",
        "pemmin-s-aura-source-leaves-untap",
        "pemmin-s-aura-source-leaves-choice",
    ]);
}
#[test]
fn counter_placement_costs_and_untap_lock_agree() {
    compare(&[
        "sinking-feeling",
        "sinking-feeling-rejects-without-mana",
        "sinking-feeling-rejects-aura-controller",
        "sinking-feeling-cost-kills-source",
    ]);
}

pub(crate) fn temporary_keywords_and_modifiers_expire_and_restrict_targets() {
    compare(&[
        "pemmin-s-aura-rejects-shrouded-target",
        "pemmin-s-aura-flying-rejects-ground-blocker",
    ]);
}

pub(crate) fn temporary_keywords_and_modifiers_expire() {
    compare(&["pemmin-s-aura-expires"]);
}
