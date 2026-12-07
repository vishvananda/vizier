// Trusted diagnostic suffix. This comparison is not a decoder or upcaster:
// old checkpoints remain confined to their pinned engine. No fixture is written.

#[test]
fn card_agent_codec_transition_probe() {
    use std::io::Write as _;

    let output = std::env::var_os("VIZIER_CARD_CODEC_PROBE_OUTPUT")
        .expect("diagnostic output path must be supplied");
    assert!(std::env::var_os(UPDATE_BASELINE_ENV).is_none());
    let expected_codec: u32 = std::env::var("VIZIER_CARD_CODEC_EXPECTED")
        .expect("host-selected codec")
        .parse()
        .expect("numeric codec");
    let common_codec: u32 = std::env::var("VIZIER_CARD_CODEC_COMMON")
        .expect("host-selected comparison codec")
        .parse()
        .expect("numeric comparison codec");
    assert!(common_codec > 0 && expected_codec >= common_codec);
    let root = Path::new(REPOSITORY_ROOT);
    let baseline = load_baseline(root);
    assert_eq!(baseline.schema, 1);
    assert_eq!(baseline.cases.len(), 24);
    let compiler = CasePackCompiler::new().expect("case pack compiler");
    let cases = baseline
        .cases
        .iter()
        .map(|expected| codec_transition_case(root, &compiler, expected, expected_codec, common_codec))
        .collect::<Vec<_>>();
    let report = serde_json::json!({
        "contract": "card-codec-transition-probe-v1",
        "schema": 1,
        "normalization": {
            "cardpack_hash": "zero256",
            "state_codec_version": common_codec,
        },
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

fn codec_transition_case(
    root: &Path,
    compiler: &CasePackCompiler,
    expected: &CaseHash,
    expected_codec: u32,
    common_codec: u32,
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
    assert_eq!(record.header.state_codec_version.0, expected_codec);
    let header = record.header.clone();
    // Only these two typed fields change in this disposable comparison record.
    // Every other authoritative field reaches the production encoder/hasher.
    record.header.cardpack_hash = Hash256([0; 32]);
    record.header.state_codec_version.0 = common_codec;
    let normalized = vizier_magic::MagicState::from_serialization_record(record);
    let wire = vizier_magic_wire::encode_snapshot_bytes(&normalized);
    serde_json::json!({
        "cluster": expected.cluster,
        "card": expected.card,
        "case": relative_case(root, &path),
        "command_trace_hash": command_trace_hash(engine),
        "event_chain_hash": hex(state.event_chain_hash()),
        "state_hash": hex(state.canonical_hash()),
        "cardpack_hash": hex(header.cardpack_hash),
        "ruleset_hash": hex(header.ruleset_hash),
        "engine_build": hex(header.engine_build),
        "format_hash": hex(header.format_hash),
        "state_codec_version": header.state_codec_version.0,
        "event_codec_version": header.event_codec_version.0,
        "state_hash_profile": header.state_hash_profile,
        "normalized_state_hash": hex(normalized.canonical_hash()),
        "normalized_wire_state_sha256": codec_transition_hex(&sha2::Sha256::digest(&wire)),
        "normalized_wire_state_hex": codec_transition_hex(&wire),
    })
}

fn codec_transition_hex(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut output, "{byte:02x}").expect("writing to String cannot fail");
    }
    output
}
