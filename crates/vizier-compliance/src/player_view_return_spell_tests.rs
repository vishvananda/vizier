//! Resolved return instructions retain their independent follow-up effects.
use super::compare_source_using;

pub(super) fn assert_return_and_surveil() {
    let cases = [
        "foundation/05-effects/return-nonland-then-surveil",
        "sets/MKM/unauthorized-exit",
        "sets/SOS/banishing-betrayal",
    ];
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = cases.map(|case| {
        let relative = format!("compliance/cases/{case}.mtg");
        let source =
            std::fs::read(root.join(&relative)).expect("canonical return and surveil case");
        (relative, source)
    });
    let sources = cases
        .iter()
        .map(|(_, source)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources)
        .expect("focused Oracle fixture compiler");
    for (relative, source) in cases {
        compare_source_using(&relative, &source, &mut run);
    }
}
