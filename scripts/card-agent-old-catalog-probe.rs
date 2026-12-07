// OFFLINE ONLY: use exact old catalog sections under the source production engine.
#[test]
fn card_agent_old_catalog_probe() {
    use std::io::Write as _;
    fn retain(path: &Path, bytes: &[u8]) {
        let mut file = std::fs::OpenOptions::new().create_new(true).write(true)
            .open(path).expect("new evidence file");
        file.write_all(bytes).expect("retain evidence");
        file.sync_all().expect("sync evidence");
    }
    assert!(std::env::var_os(UPDATE_BASELINE_ENV).is_none());
    let output = std::path::PathBuf::from(std::env::var_os("VIZIER_OLD_CATALOG_OUTPUT").expect("output"));
    let input = std::env::var_os("VIZIER_OLD_CATALOG_INPUT").map(std::path::PathBuf::from);
    let root = Path::new(REPOSITORY_ROOT);
    let baseline = load_baseline(root);
    assert_eq!(baseline.cases.len(), 24);
    let compiler = if input.is_none() { Some(CasePackCompiler::new().expect("base compiler")) } else { None };
    let mut cases = Vec::new();
    for (index, expected) in baseline.cases.iter().enumerate() {
        let prefix = format!("case-{index:02}");
        let source = std::fs::read_to_string(root.join(&expected.case)).expect("unchanged case");
        let parsed = parse_input(&source, &expected.case).expect("parse case");
        let pack = if let Some(input) = &input {
            let catalog = std::fs::read(input.join(format!("{prefix}-catalog.bin"))).expect("old catalog");
            let rules = std::fs::read(input.join(format!("{prefix}-rules.bin"))).expect("old rules");
            let hash = std::fs::read(input.join(format!("{prefix}-hash.bin"))).expect("old hash");
            let (catalog, rules) = vizier_content_magic::LoadedCardPack::offline_load_sections(&catalog, &rules).expect("decode old sections");
            vizier_magic::CardPack::from_compiled_catalog(catalog, rules,
                Hash256(hash.try_into().expect("exact old hash"))).expect("normal runtime admission")
        } else {
            let pack = compiler.as_ref().expect("base compiler")
                .compile_with_overlay_hash(&parsed.definitions, &parsed.overlay_hash).expect("compile base");
            let (catalog, rules) = vizier_content_magic::LoadedCardPack::offline_catalog_sections(pack.catalog(), pack.ruleset()).expect("encode sections");
            retain(&output.join(format!("{prefix}-catalog.bin")), &catalog);
            retain(&output.join(format!("{prefix}-rules.bin")), &rules);
            retain(&output.join(format!("{prefix}-hash.bin")), &pack.canonical_hash().0);
            pack
        };
        let input = elaborate_input(parsed, &pack).expect("elaborate with exact old catalog");
        let executed = execute_fixture(build_fixture(&input, pack).expect("fixture"), &input).expect("execute");
        assert_eq!(executed.report.category, CaseCategory::Legal);
        let engine = &executed.fixture.engine;
        let record = engine.serialization_record();
        assert_eq!(MagicEngine::production_replay(record.initial_state.clone(), &record.batches).expect("production replay"), record.state);
        assert_eq!(command_trace_hash(engine), expected.command_trace_hash);
        assert_eq!(hex(record.state.event_chain_hash()), expected.event_chain_hash);
        assert_eq!(hex(record.state.canonical_hash()), expected.state_hash);
        retain(&output.join(format!("{prefix}-replay.bin")), &vizier_magic_wire::encode_replay_bytes(&record.initial_state, &record.batches));
        retain(&output.join(format!("{prefix}-state.bin")), &vizier_magic_wire::encode_snapshot_bytes(&record.state));
        cases.push(serde_json::json!({"case": expected.case, "command_trace_hash": expected.command_trace_hash,
            "event_chain_hash": expected.event_chain_hash, "state_hash": expected.state_hash}));
    }
    retain(&output.join("old-catalog-results.json"), &serde_json::to_vec_pretty(&serde_json::json!({
        "kind": "offline-old-catalog-only", "acceptance": false, "cases": cases})).expect("results"));
}
