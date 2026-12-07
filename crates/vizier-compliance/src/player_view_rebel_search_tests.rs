//! The same recruitment choices execute through native and recipient roots.
pub(crate) fn recruitment_foundations_agree_through_player_view() {
    compare(&[
        ("foundation/rebel-search/inclusive-2", 0),
        ("foundation/rebel-search/inclusive-3", 0),
        ("foundation/rebel-search/inclusive-5", 0),
        ("foundation/rebel-search/permanent-types", 0),
        ("foundation/rebel-search/declined", 0),
        ("foundation/rebel-search/too-expensive", 1),
        ("foundation/rebel-search/wrong-subtype", 1),
        ("foundation/rebel-search/foreign-library", 1),
        ("foundation/rebel-search/wrong-zone", 1),
        ("foundation/rebel-search/insufficient-mana", 1),
        ("foundation/rebel-search/summoning-sickness", 1),
        ("foundation/rebel-search/already-tapped", 1),
    ]);
    compare_archived_permanent_types();
    let source = include_str!("testdata/rebel-search-inclusive-0-original.mtg")
        .replace("\"rebel\"", "\"rebel\", \"boundary:recipient-root-order\"");
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "rebel-search-inclusive-zero",
        source.as_bytes(),
        include_str!("testdata/rebel-search-inclusive-0-original.check"),
    )]);
}

pub(crate) fn recruitment_exemplars_agree_through_player_view() {
    compare(&[
        ("sets/MMQ/ramosian-commander", 0),
        ("sets/MMQ/ramosian-lieutenant", 0),
        ("sets/MMQ/ramosian-sergeant", 0),
        ("sets/TSP/amrou-scout", 0),
    ]);
}

fn compare(cases: &[(&str, u8)]) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = cases
        .iter()
        .map(|(name, expected)| {
            let path = format!("compliance/cases/{name}.mtg");
            let source = std::fs::read_to_string(root.join(&path)).unwrap();
            let check = std::fs::read_to_string(root.join(&path).with_extension("check")).unwrap();
            (path, source, check, *expected)
        })
        .collect::<Vec<_>>();
    let sources = cases
        .iter()
        .map(|(_, source, _, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let oracle = include_str!("../../../fixtures/cards/rebel-search-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<vizier_content_magic::CardSource>(line).unwrap())
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle).unwrap();
    for (path, source, check, expected) in cases {
        let audited = source.replace("\"rebel\"", "\"rebel\", \"boundary:recipient-root-order\"");
        assert_ne!(source, audited);
        let native = run(source.as_bytes(), &path, crate::ExecutionPath::Native);
        let recipient = run(audited.as_bytes(), &path, crate::ExecutionPath::PlayerView);
        for (boundary, result) in [("native", &native), ("recipient", &recipient)] {
            assert_eq!(
                result.code,
                expected,
                "{boundary} {path}: {}",
                String::from_utf8_lossy(&result.output)
            );
        }
        if expected == 0 {
            assert_eq!(native.output, recipient.output, "{path}");
            let output = String::from_utf8_lossy(&native.output);
            for fact in check.lines().filter(|line| line.contains(" = ")) {
                assert!(
                    output.lines().any(|line| line.trim() == fact.trim()),
                    "{path}: missing {fact}\n{output}"
                );
            }
        }
    }
}

fn compare_archived_permanent_types() {
    // The admitted Rebel printings lack land and planeswalker types, so keep
    // the original type-query proof in this paired regression.
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let path = "crates/vizier-compliance/src/testdata/rebel-search-permanent-types-original.mtg";
    let source = std::fs::read_to_string(root.join(path)).unwrap();
    let check_path =
        "crates/vizier-compliance/src/testdata/rebel-search-permanent-types-original.check";
    let check = std::fs::read_to_string(root.join(check_path)).unwrap();
    let sources = [source.as_bytes()];
    let oracle = include_str!("../../../fixtures/cards/rebel-search-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<vizier_content_magic::CardSource>(line).unwrap())
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle).unwrap();
    let audited = source.replace("\"rebel\"", "\"rebel\", \"boundary:recipient-root-order\"");
    assert_ne!(source, audited);
    let native = run(source.as_bytes(), path, crate::ExecutionPath::Native);
    let recipient = run(audited.as_bytes(), path, crate::ExecutionPath::PlayerView);
    for (boundary, result) in [("native", &native), ("recipient", &recipient)] {
        assert_eq!(
            result.code,
            0,
            "{boundary} {path}: {}",
            String::from_utf8_lossy(&result.output)
        );
    }
    assert_eq!(native.output, recipient.output, "{path}");
    let output = String::from_utf8_lossy(&native.output);
    for fact in check.lines().filter(|line| line.contains(" = ")) {
        assert!(
            output.lines().any(|line| line.trim() == fact.trim()),
            "{path}: missing {fact}\n{output}"
        );
    }
}

#[test]
fn hypothetical_zero_mana_recruitment_retains_paired_recipient_roots() {
    let source = include_str!("testdata/rebel-search-inclusive-0-original.mtg")
        .replace("\"rebel\"", "\"rebel\", \"boundary:recipient-root-order\"");
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "rebel-search-inclusive-zero",
        source.as_bytes(),
        include_str!("testdata/rebel-search-inclusive-0-original.check"),
    )]);
}

#[test]
fn hypothetical_nonpermanent_rebel_is_excluded_from_recruitment_choice() {
    let original = include_str!("testdata/rebel-search-nonpermanent-original.mtg");
    let audited = original.replace(
        "\"rebel\", \"mana-value\"",
        "\"rebel\", \"boundary:recipient-root-order\", \"mana-value\"",
    );
    assert_ne!(audited, original);
    let choose_permanent = audited.replace("choice 0 = $target;", "choice 0 = $eligible;");
    assert_ne!(choose_permanent, audited);
    let mut run = crate::adapter::fixture_session_for_sources(&[audited.as_bytes()])
        .expect("private recruitment compiler");
    for boundary in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let refusal = run(audited.as_bytes(), "nonpermanent-rebel-choice", boundary);
        assert_eq!(refusal.code, 1);
        assert!(
            String::from_utf8_lossy(&refusal.output).contains("chosen object is not eligible"),
            "{boundary:?}: {}",
            String::from_utf8_lossy(&refusal.output),
        );
    }
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "rebel-search-nonpermanent-original",
            audited.as_bytes(),
            include_str!("testdata/rebel-search-nonpermanent-original.check"),
        ),
        (
            "rebel-search-nonpermanent-matched-permanent",
            choose_permanent.as_bytes(),
            "legal;
$source.tapped = true;
$eligible.zone = battlefield;
$target.zone = A.library;
stack.objects = [];
",
        ),
    ]);
}
