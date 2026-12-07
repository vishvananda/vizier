//! Descend extends Magic's permanent-set layer condition, not zone visibility,
//! effects, costs or continuations. Its count aggregates through the kernel.
//! Shared aggregation owner: `vizier_engine::query_aggregate::integer`; Magic
//! owns `state::characteristics::graveyard_count` qualification. The proof cases cover 4/8 thresholds, multi-type cards counted once, foreign
//! graveyards/nonpermanents, stat/keyword grants and loss after a zone change.
//! Their recipient-root-order tag checks both wire views and independent roots
//! at initialization and every command, including cast/payment and resolution.
//! Local `PlayerView` proof is provided here; unified-base admission is unverified.
use crate::ExecutionPath;

const FOUNDATION: &[&str] = &[
    "eight",
    "flying-near-miss",
    "flying",
    "four",
    "lifelink-near-miss",
    "lifelink",
    "loss",
    "near-miss",
];
const EXEMPLARS: &[&str] = &[
    "basking-capybara",
    "didact-echo",
    "echo-of-dusk",
    "frilled-cave-wurm",
];

fn compare_cases(paths: &[String]) {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ));
    let sources = paths
        .iter()
        .map(|path| std::fs::read(root.join(format!("{path}.mtg"))).unwrap())
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(
        &sources.iter().map(Vec::as_slice).collect::<Vec<_>>(),
    )
    .unwrap();
    for (path, source) in paths.iter().zip(&sources) {
        let expected = std::fs::read_to_string(root.join(format!("{path}.check"))).unwrap();
        let native_source = String::from_utf8(source.clone())
            .unwrap()
            .replace("\"boundary:recipient-root-order\", ", "");
        let native = execute(native_source.as_bytes(), path, ExecutionPath::Native);
        let recipient = execute(source, path, ExecutionPath::PlayerView);
        let code = u8::from(expected.starts_with("illegal;"));
        let native_output = String::from_utf8(native.output).unwrap();
        let recipient_output = String::from_utf8(recipient.output).unwrap();
        assert_eq!(native.code, code, "{path}: {native_output}");
        assert_eq!(recipient.code, code, "{path}: {recipient_output}");
        if code == 0 {
            assert_eq!(native_output, recipient_output, "{path}");
            for assertion in expected.lines().filter(|line| !line.is_empty()) {
                assert!(
                    native_output.lines().any(|line| line == assertion),
                    "{path}: missing {assertion}\n{native_output}"
                );
            }
        }
    }
}

pub(crate) fn descend_generic_proofs_agree_through_recipient_roots() {
    compare_cases(
        &FOUNDATION
            .iter()
            .map(|slug| format!("foundation/05-effects/descend-{slug}"))
            .collect::<Vec<_>>(),
    );
}

pub(crate) fn descend_exemplars_agree_through_recipient_roots() {
    compare_cases(
        &EXEMPLARS
            .iter()
            .map(|slug| format!("sets/LCI/{slug}"))
            .collect::<Vec<_>>(),
    );
}
