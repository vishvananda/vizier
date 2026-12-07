//! Read ahead reuses the Saga and public integer-choice paths, including their
//! issued continuations and independent, wire-round-tripped recipient roots.
//! Recipient impact: `vizier_content_magic::read_ahead::CHAPTER_SLOT` distinguishes
//! the chapter choice without adding a wire variant. `game::saga` consumes it
//! on entry and observes ordinary lore changes afterwards. The first, grouped,
//! final and later-crossed cases cover choice suspension, entry, trigger
//! placement, resolution and sacrifice; ordinary-number-near-miss and rejected
//! bounds cover refusal. Public Domain cases use the printed Weatherseed Treaty
//! and the shared captured-effect path. The former synthetic count, expiration
//! and incarnation scenarios remain paired regressions in isolated Rust data.
pub(crate) fn entry_variants_agree_through_both_recipient_roots() {
    assert_cases(&[
        ("foundation/read-ahead/first-entry", 0),
        ("foundation/read-ahead/grouped-entry", 0),
        ("foundation/read-ahead/final-entry", 0),
        ("foundation/saga/read-ahead-effect-entry", 0),
        ("foundation/saga/read-ahead-final-entry", 0),
    ]);
    archived_entry_boundaries_agree_through_both_recipient_roots();
}

pub(crate) fn later_counters_and_refusals_agree_through_both_recipient_roots() {
    assert_cases(&[
        ("foundation/read-ahead/ordinary-near-miss", 0),
        ("foundation/read-ahead/ordinary-number-near-miss", 0),
        ("foundation/read-ahead/reject-zero", 1),
        ("foundation/read-ahead/reject-above-final", 1),
    ]);
}

pub(crate) fn domain_capture_and_expiration_agree_through_both_recipient_roots() {
    assert_cases(&[
        ("foundation/read-ahead/domain-captured", 0),
        ("foundation/read-ahead/domain-expires", 0),
    ]);
    assert_archived_case(
        "domain-captured-original",
        include_str!("testdata/domain-captured-original.mtg"),
        include_str!("testdata/domain-captured-original.check"),
    );
    assert_archived_case(
        "domain-expires-original",
        include_str!("testdata/domain-expires-original.mtg"),
        include_str!("testdata/domain-expires-original.check"),
    );
}

pub(crate) fn treaty_exemplar_agrees_through_both_recipient_roots() {
    assert_cases(&[("sets/DMU/the-weatherseed-treaty", 0)]);
}

fn assert_cases(cases: &[(&str, u8)]) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let sources = cases
        .iter()
        .map(|(case, _)| std::fs::read(root.join(format!("compliance/cases/{case}.mtg"))).unwrap())
        .collect::<Vec<_>>();
    // The focused compiler selects Oracle records by name, while the public
    // fixtures use IDs. Include equivalent named inputs solely for selection.
    let named_sources = sources
        .iter()
        .map(|source| {
            let mut named = String::from_utf8(source.clone()).unwrap();
            named = named.replace("compliance = 5;", "compliance = 3;");
            for (oracle_id, name) in [
                (
                    "7d723a6f-854f-43df-9401-a4eb0c0f639f",
                    "The Weatherseed Treaty",
                ),
                ("4598c221-b111-4bde-b4dc-673186c4efe6", "Book of Mazarbul"),
                ("b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6", "Forest"),
                ("c623bc4b-7fc1-4bc1-84e9-71c301dd402f", "Sanctuary Cat"),
                ("32c10a3e-85b0-49af-9b23-81d0b7e407df", "Balduvian Bears"),
                ("b2c6aa39-2d2a-459c-a555-fb48ba993373", "Island"),
                ("c8d95ca8-7d12-4072-aeaf-e20f248c7e39", "Scrubland"),
                ("a3fb7228-e76b-4e96-a40e-20b5fed75685", "Mountain"),
                ("837182db-1bf3-4a2c-bd01-1af9d9873561", "Unsummon"),
            ] {
                named = named.replace(
                    &format!("card oracle \"{oracle_id}\""),
                    &format!("card \"{name}\""),
                );
            }
            named
        })
        .collect::<Vec<_>>();
    let borrowed = sources
        .iter()
        .map(Vec::as_slice)
        .chain(named_sources.iter().map(String::as_bytes))
        .collect::<Vec<_>>();
    let oracle = include_str!("../../../fixtures/cards/read-ahead-exemplar.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<vizier_content_magic::CardSource>(line).unwrap())
        .chain(
            include_str!("../../../fixtures/cards/domain-exemplar.jsonl")
                .lines()
                .map(|line| {
                    serde_json::from_str::<vizier_content_magic::CardSource>(line).unwrap()
                }),
        )
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&borrowed, &oracle).unwrap();
    for ((case, expected), source) in cases.iter().zip(&sources) {
        let native = run(source, case, crate::ExecutionPath::Native);
        let recipient = run(source, case, crate::ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            *expected,
            "{case}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            *expected,
            "{case}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        if *expected == 0 {
            assert_eq!(native.output, recipient.output, "{case}");
            let facts =
                std::fs::read_to_string(root.join(format!("compliance/cases/{case}.check")))
                    .unwrap();
            let observed = String::from_utf8(native.output).unwrap();
            for fact in facts.lines().filter(|fact| !fact.is_empty()) {
                assert!(
                    observed.lines().any(|line| line == fact),
                    "{case}: missing {fact}:\n{observed}"
                );
            }
        }
    }
}

fn archived_entry_boundaries_agree_through_both_recipient_roots() {
    assert_archived_case(
        "read-ahead-effect-entry-original",
        include_str!("testdata/read-ahead-effect-entry-original.mtg"),
        include_str!("testdata/read-ahead-effect-entry-original.check"),
    );
    assert_archived_case(
        "read-ahead-final-entry-original",
        include_str!("testdata/read-ahead-final-entry-original.mtg"),
        include_str!("testdata/read-ahead-final-entry-original.check"),
    );
    assert_archived_case(
        "read-ahead-grouped-entry-original",
        include_str!("testdata/read-ahead-grouped-entry-original.mtg"),
        include_str!("testdata/read-ahead-grouped-entry-original.check"),
    );
    assert_archived_case(
        "read-ahead-ordinary-number-near-miss-original",
        include_str!("testdata/read-ahead-ordinary-number-near-miss-original.mtg"),
        include_str!("testdata/read-ahead-ordinary-number-near-miss-original.check"),
    );
}

fn assert_archived_case(name: &str, source: &str, check: &str) {
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_bytes()]).unwrap();
    let native = run(source.as_bytes(), name, crate::ExecutionPath::Native);
    let recipient = run(source.as_bytes(), name, crate::ExecutionPath::PlayerView);
    assert_eq!(
        native.code,
        0,
        "native {name}: {}",
        String::from_utf8_lossy(&native.output)
    );
    assert_eq!(
        recipient.code,
        0,
        "recipient {name}: {}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(native.output, recipient.output, "{name}");
    let observed = String::from_utf8(native.output).unwrap();
    for fact in check.lines().filter(|line| !line.is_empty()) {
        assert!(
            observed.lines().any(|line| line == fact),
            "{name}: missing {fact}:\n{observed}"
        );
    }
}

#[test]
fn concurrent_resolving_pumps_bind_exact_incarnations_through_both_recipients() {
    assert_cases(&[
        ("foundation/radiance/pump-incarnations", 0),
        ("foundation/read-ahead/domain-incarnations", 0),
    ]);
    assert_archived_case(
        "domain-incarnations-original",
        include_str!("testdata/domain-incarnations-original.mtg"),
        include_str!("testdata/domain-incarnations-original.check"),
    );
}

#[test]
fn simultaneous_lore_crosses_both_later_chapters_through_both_roots() {
    let source = include_str!("testdata/read-ahead-crossed-chapters-original.mtg");
    let expected = include_str!("testdata/read-ahead-crossed-chapters-original.check");
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_bytes()]).unwrap();
    let native = run(
        source.as_bytes(),
        "read-ahead-crossed",
        crate::ExecutionPath::Native,
    );
    let recipient = run(
        source.as_bytes(),
        "read-ahead-crossed",
        crate::ExecutionPath::PlayerView,
    );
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
    for fact in expected.lines().filter(|line| !line.is_empty()) {
        assert!(
            observed.lines().any(|line| line == fact),
            "missing {fact}:\n{observed}"
        );
    }
}
