use super::*;

const SOURCE: &str = include_str!("../../../fixtures/cards/vertical-slice.jsonl");

fn serial(source: &str, ruleset: &Ruleset) -> Result<Vec<CompiledCard>, CardPackCompileError> {
    source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            crate::compile_oracle_fixture(line, ruleset).map_err(CardPackCompileError::Compilation)
        })
        .collect()
}

fn ordered(
    source: &str,
    ruleset: &Ruleset,
    workers: usize,
) -> Result<Vec<CompiledCard>, CardPackCompileError> {
    compile_source_in_batches(source, ruleset, workers, crate::compile_oracle_fixture)
}

#[test]
fn ordered_compilation_matches_serial_across_blanks_batches_and_rows() {
    let ruleset = default_ruleset().unwrap();
    let lines: Vec<_> = SOURCE.lines().take(3).collect();
    assert_eq!(lines.len(), 3);
    let source = format!(" \r\n{}\r\n\t\r\n{}\n\n{}\n", lines[2], lines[0], lines[1]);
    let expected = serial(&source, &ruleset).unwrap();
    assert_eq!(expected.len(), 3);
    for workers in [1, 2, 4] {
        assert_eq!(ordered(&source, &ruleset, workers).unwrap(), expected);
        assert!(ordered(" \n\t\r\n", &ruleset, workers).unwrap().is_empty());
    }
    let many = format!("{}\n", lines[0]).repeat(129);
    assert_eq!(
        ordered(&many, &ruleset, 4).unwrap(),
        serial(&many, &ruleset).unwrap()
    );
}

#[test]
fn ordered_compilation_returns_the_earliest_error() {
    let ruleset = default_ruleset().unwrap();
    let valid = SOURCE.lines().next().unwrap();
    // Errors cross both chunk and batch boundaries and have different diagnostics.
    let prefix = format!("{valid}\n").repeat(63);
    let source = format!("{prefix}\n \n{{\n{valid}\nnot json\n");
    let expected = format!("{:?}", serial(&source, &ruleset).unwrap_err());
    for workers in [1, 2, 4] {
        assert_eq!(
            format!("{:?}", ordered(&source, &ruleset, workers).unwrap_err()),
            expected
        );
    }
    let same_batch = format!("{valid}\n{{\n{valid}\nnot json\n");
    let expected = format!("{:?}", serial(&same_batch, &ruleset).unwrap_err());
    assert_eq!(
        format!("{:?}", ordered(&same_batch, &ruleset, 4).unwrap_err()),
        expected
    );
}

#[test]
fn ordered_link_uses_the_same_promotion_and_ledger_path() {
    let ruleset = default_ruleset().unwrap();
    let base = crate::compiler_ruleset::stable_base_ruleset().unwrap();
    let source = SOURCE.lines().take(3).collect::<Vec<_>>().join("\n");
    let evidence = crate::draft_evidence(&serial(&source, &ruleset).unwrap()).unwrap();
    let earlier_source = SOURCE.lines().take(2).collect::<Vec<_>>().join("\n");
    let earlier_evidence =
        crate::draft_evidence(&serial(&earlier_source, &ruleset).unwrap()).unwrap();
    let mut serial_ledger = IdLedger::default();
    link_cardpack_with_rulesets(
        &earlier_source,
        &earlier_evidence,
        &ruleset,
        &base,
        oracle_fixture_fingerprint(),
        crate::compile_oracle_fixture,
        Some(&mut serial_ledger),
    )
    .unwrap();
    let mut ordered_ledger = serial_ledger.clone();
    let serial_pack = link_cardpack_with_rulesets(
        &source,
        &evidence,
        &ruleset,
        &base,
        oracle_fixture_fingerprint(),
        crate::compile_oracle_fixture,
        Some(&mut serial_ledger),
    )
    .unwrap();
    let ordered_pack = link_cardpack_with_rulesets_using(
        &source,
        &evidence,
        &ruleset,
        &base,
        oracle_fixture_fingerprint(),
        |source, ruleset| ordered(source, ruleset, 4),
        Some(&mut ordered_ledger),
    )
    .unwrap();
    assert_eq!(ordered_pack, serial_pack);
    assert_eq!(ordered_ledger, serial_ledger);

    let before = ordered_ledger.clone();
    let serial_error = link_cardpack_with_rulesets(
        &earlier_source,
        &evidence,
        &ruleset,
        &base,
        oracle_fixture_fingerprint(),
        crate::compile_oracle_fixture,
        Some(&mut serial_ledger),
    )
    .unwrap_err();
    let error = link_cardpack_with_rulesets_using(
        &earlier_source,
        &evidence,
        &ruleset,
        &base,
        oracle_fixture_fingerprint(),
        |source, ruleset| ordered(source, ruleset, 4),
        Some(&mut ordered_ledger),
    )
    .unwrap_err();
    assert!(matches!(&error, CardPackCompileError::Evidence(_)));
    assert_eq!(format!("{error:?}"), format!("{serial_error:?}"));
    assert_eq!(ordered_ledger, before);
    assert_eq!(serial_ledger, before);
}

#[test]
fn oversized_evidence_preserves_compile_order_but_link_rejects_before_work() {
    let ruleset = default_ruleset().unwrap();
    let source = " ".repeat(MAX_SOURCE_BYTES + 1);
    let evidence =
        crate::draft_evidence(&serial(SOURCE.lines().next().unwrap(), &ruleset).unwrap()).unwrap();
    assert!(ordered(&source, &ruleset, 4).unwrap().is_empty());
    let malformed = format!("{{\n{source}");
    assert_eq!(
        format!("{:?}", ordered(&malformed, &ruleset, 4).unwrap_err()),
        format!("{:?}", serial(&malformed, &ruleset).unwrap_err())
    );
    let mut ledger = IdLedger::default();
    let before = ledger.clone();
    let error = link_cardpack_with_rulesets_using(
        &source,
        &evidence,
        &ruleset,
        &ruleset,
        oracle_fixture_fingerprint(),
        |_, _| panic!("oversized source must not compile"),
        Some(&mut ledger),
    )
    .unwrap_err();
    assert!(matches!(
        error,
        CardPackCompileError::Artifact(ArtifactError::ArtifactTooLarge)
    ));
    assert_eq!(ledger, before);
}

#[test]
fn published_snapshot_ordered_link_matches_serial_and_recompiles() {
    use std::num::NonZeroUsize;

    let snapshot = crate::published_test_sources::snapshot();
    let ruleset = default_ruleset().unwrap();
    let rows = crate::published_test_sources::supported_source()
        .lines()
        .filter(|line| !line.trim().is_empty())
        .take(3)
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 3);
    let source = rows.join("\n");
    let compile_serial = |source: &str| {
        source
            .lines()
            .map(|line| snapshot.compile_json_line(line, &ruleset).unwrap())
            .collect::<Vec<_>>()
    };
    let cards = compile_serial(&source);
    let evidence = crate::draft_evidence(&cards).unwrap();
    let earlier = rows[..2].join("\n");
    let earlier_evidence = crate::draft_evidence(&compile_serial(&earlier)).unwrap();
    let mut serial_ledger = IdLedger::default();
    snapshot
        .link_ledger_release(&earlier, &earlier_evidence, &mut serial_ledger)
        .unwrap();
    for count in [1, 4] {
        let mut expected_ledger = serial_ledger.clone();
        let mut ordered_ledger = serial_ledger.clone();
        let serial = snapshot
            .link_ledger_release(&source, &evidence, &mut expected_ledger)
            .unwrap();
        let ordered = snapshot
            .link_ledger_release_ordered(
                &source,
                &evidence,
                &mut ordered_ledger,
                NonZeroUsize::new(count).unwrap(),
            )
            .unwrap();
        assert_eq!(ordered, serial);
        assert_eq!(ordered_ledger, expected_ledger);
        assert_eq!(
            snapshot
                .compile_source_ordered(&source, &ruleset, NonZeroUsize::new(count).unwrap())
                .unwrap(),
            cards
        );
        // Linking must compile the source again, not reuse evidence from above.
        let invalid = format!("{source}\n{{");
        let before = ordered_ledger.clone();
        assert!(matches!(
            snapshot.link_ledger_release_ordered(
                &invalid,
                &evidence,
                &mut ordered_ledger,
                NonZeroUsize::new(count).unwrap(),
            ),
            Err(CardPackCompileError::Compilation(_))
        ));
        assert_eq!(ordered_ledger, before);
    }
}
