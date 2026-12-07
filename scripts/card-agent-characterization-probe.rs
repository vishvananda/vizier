// Trusted diagnostic suffix for the unchanged characterization_tests.rs module.
// Append only in an isolated, exactly pinned diagnostic worktree. This test does
// not update the production baseline or grant validation credit by itself.

#[test]
fn card_agent_publication_probe() {
    use std::io::Write as _;

    let output = std::env::var_os("VIZIER_CARD_CHARACTERIZATION_PROBE_OUTPUT")
        .expect("diagnostic output path must be supplied");
    assert!(
        std::env::var_os(UPDATE_BASELINE_ENV).is_none(),
        "diagnostics must not update the production baseline"
    );
    let root = Path::new(REPOSITORY_ROOT);
    let baseline = load_baseline(root);
    assert_eq!(baseline.schema, 1);
    assert_eq!(baseline.cases.len(), 24);
    let compiler = CasePackCompiler::new().expect("case pack compiler");
    let cases = baseline
        .cases
        .iter()
        .map(|expected| card_agent_probe_case(root, &compiler, expected))
        .collect::<Vec<_>>();
    let report = serde_json::json!({
        "schema": 1,
        "normalization": "match_header.cardpack_hash=zero256",
        "hash_domains": baseline.hash_domains,
        "cases": cases,
    });
    let mut encoded = serde_json::to_vec_pretty(&report).expect("serialize diagnostic report");
    encoded.push(b'\n');
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .expect("create new diagnostic report");
    file.write_all(&encoded).expect("write diagnostic report");
    file.sync_all().expect("sync diagnostic report");
}

fn card_agent_probe_case(
    root: &Path,
    compiler: &CasePackCompiler,
    expected: &CaseHash,
) -> serde_json::Value {
    use sha2::Digest as _;

    let path = root.join(&expected.case);
    let source = std::fs::read_to_string(&path).expect("read compliance case");
    let parsed = parse_input(&source, &expected.case).expect("parse compliance case");
    let pack = compiler
        .compile_with_overlay_hash(&parsed.definitions, &parsed.overlay_hash)
        .expect("compile compliance card pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate compliance case");
    let fixture = build_fixture(&input, pack).expect("build production fixture");
    let executed = execute_fixture(fixture, &input).expect("execute production fixture");
    assert_eq!(executed.report.category, CaseCategory::Legal);
    let engine = &executed.fixture.engine;
    let state = engine.state();
    let mut record = state.serialization_record();
    let cardpack_hash = hex(record.header.cardpack_hash);
    let ruleset_hash = hex(record.header.ruleset_hash);
    let engine_build = hex(record.header.engine_build);
    let format_hash = hex(record.header.format_hash);
    // This is the sole normalization. Every other header field and all other
    // authoritative state sections must compare exactly across the two builds.
    record.header.cardpack_hash = Hash256([0; 32]);
    let normalized = vizier_magic::MagicState::from_serialization_record(record);
    let wire = vizier_magic_wire::encode_snapshot_bytes(&normalized);
    let wire_digest = sha2::Sha256::digest(&wire);
    serde_json::json!({
        "cluster": expected.cluster,
        "card": expected.card,
        "case": relative_case(root, &path),
        "command_trace_hash": command_trace_hash(engine),
        "event_chain_hash": hex(state.event_chain_hash()),
        "cardpack_hash": cardpack_hash,
        "ruleset_hash": ruleset_hash,
        "engine_build": engine_build,
        "format_hash": format_hash,
        "normalized_state_hash": hex(normalized.canonical_hash()),
        "normalized_wire_state_sha256": card_agent_probe_bytes_hex(&wire_digest),
        "normalized_wire_state_hex": card_agent_probe_bytes_hex(&wire),
    })
}

fn card_agent_probe_bytes_hex(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut output, "{byte:02x}").expect("writing to String cannot fail");
    }
    output
}
