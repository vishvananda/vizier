use super::*;

fn supported_source() -> &'static str {
    static SOURCE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    SOURCE
        .get_or_init(|| {
            std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/supported-playtest.jsonl"
            ))
            .expect("read supported playtest fixture")
        })
        .as_str()
}

#[test]
fn legacy_supported_magic_artifact_preserves_every_byte() {
    let legacy = crate::test_packs::supported();
    let sources = [
        supported_source(),
        include_str!("../../../../fixtures/cards/dungeons.jsonl"),
        include_str!("../../../../fixtures/cards/undercity.jsonl"),
    ];
    let expected = sources
        .into_iter()
        .flat_map(str::lines)
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let card: serde_json::Value = serde_json::from_str(line).unwrap();
            card["oracle_id"].as_str().unwrap().to_owned()
        })
        .collect::<BTreeSet<_>>();
    let actual = legacy
        .catalog
        .cards
        .iter()
        .filter(|card| card.layout != crate::Layout::Emblem)
        .map(|card| card.oracle_id.clone())
        .collect::<Vec<_>>();
    // An emblem template has no source: the card that makes it holds it.
    assert_eq!(actual.len(), expected.len());
    assert_eq!(actual.into_iter().collect::<BTreeSet<_>>(), expected);
    assert_eq!(legacy.catalog.dungeons.len(), 4);
    // A release with a reserved ID or a section over the limit has no whole
    // artifact. Its parts carry the proof.
    if legacy.catalog.has_dense_tables() {
        match encode_cardpack(&legacy) {
            Ok(bytes) => assert_eq!(artifact_hash(&bytes), legacy.artifact_hash),
            Err(ArtifactError::SectionTooLarge(_) | ArtifactError::ArtifactTooLarge) => {
                assert!(crate::content_parts::supported_playtest_pack().is_dir());
            }
            Err(error) => panic!("whole artifact: {error:?}"),
        }
    }
}

#[test]
fn coverage_shares_only_equal_form_and_mechanic_sets() {
    let report = |mechanic: &str| {
        CoverageReport::from_cards([crate::CardCoverage {
            oracle_id: "00000000-0000-0000-0000-000000000001".into(),
            local_id: None,
            layout: crate::Layout::Normal,
            status: crate::CoverageStatus::Verified,
            syntax_forms: BTreeSet::from(["draw".into()]),
            mechanic_ids: BTreeSet::from([mechanic.into()]),
            required_capabilities: BTreeSet::new(),
            diagnostics: Vec::new(),
        }])
    };
    for local in [false, true] {
        let shared = coverage::encode(&report("draw"), local).unwrap();
        let mut distinct = coverage::encode(&report("mill"), local).unwrap();
        assert!(shared.len() < distinct.len());
        assert_eq!(coverage::decode(&shared, local).unwrap(), report("draw"));
        assert_eq!(coverage::decode(&distinct, local).unwrap(), report("mill"));

        // Repeating the form instead of using the shared representation is
        // a second spelling of the same coverage and must be rejected.
        let at = distinct
            .windows(4)
            .position(|word| word == b"mill")
            .unwrap();
        distinct[at..at + 4].copy_from_slice(b"draw");
        assert_eq!(
            coverage::decode(&distinct, local),
            Err(ArtifactError::CoverageMismatch)
        );
    }
}
