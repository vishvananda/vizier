//! Paired delivery proofs exercise serialized views and independent recipient roots.
pub(super) fn delivery_and_decline_agree() {
    conditional_counter_offer_agrees();
    promised_prohibition_rejects_for_both_recipients();
    exemplar_prohibition_rejects_for_both_recipients();
    super::compare_source(
        "gift-modal-migration-original",
        include_bytes!("testdata/gift-modal-migration-original.mtg"),
    );
    for name in [
        "card",
        "card-declined",
        "food",
        "treasure",
        "fish",
        "octopus",
        "extra-turn",
        "entry",
        "entry-declined",
        "entry-unpromised",
        "rider-declined",
        "rider-promised",
        "illegal-target",
        "entry-rider",
        "ban-declined",
    ] {
        super::compare(&format!(
            "compliance/cases/foundation/02-casting/gift-{name}.mtg"
        ));
    }
}

fn exemplar_prohibition_rejects_for_both_recipients() {
    let relative = "compliance/cases/sets/HOB/bilbo-s-gambit.mtg";
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let source = std::fs::read_to_string(root.join(relative)).unwrap();
    let (prefix, suffix) = source.rsplit_once('}').unwrap();
    let source = format!("{prefix}  A cast $spell;\n}}{suffix}");
    assert_prohibited_cast(source.as_bytes(), relative);
}

fn promised_prohibition_rejects_for_both_recipients() {
    let relative = "compliance/cases/foundation/02-casting/gift-ban-promised.mtg";
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let source = std::fs::read(root.join(relative)).unwrap();
    assert_prohibited_cast(&source, relative);
}

fn conditional_counter_offer_agrees() {
    super::compare("compliance/cases/sets/BLB/long-river-s-pull.mtg");
}

fn assert_prohibited_cast(source: &[u8], relative: &str) {
    let mut run = crate::adapter::fixture_session_for_sources(&[source]).unwrap();
    let native = run(source, relative, crate::ExecutionPath::Native);
    assert_eq!(native.code, 1, "{:?}", native.output);
    assert_eq!(native.output, b"cast_timing_restriction");
    let recipient = run(source, relative, crate::ExecutionPath::PlayerView);
    assert_eq!(recipient.code, 1, "{:?}", recipient.output);
    let output = String::from_utf8_lossy(&recipient.output);
    assert!(
        output.contains("InvalidAction") && output.contains("CastSpell"),
        "{output}"
    );
}
