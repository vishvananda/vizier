// OFFLINE evidence only. Preserve original payloads and production replay checks.
#[test]
fn card_agent_vocabulary_trace_probe() {
    use std::io::Write as _;
    fn retain(path: &Path, bytes: &[u8]) {
        let mut file = std::fs::OpenOptions::new().create_new(true).write(true)
            .open(path).expect("create new trace evidence");
        file.write_all(bytes).expect("write trace evidence");
        file.sync_all().expect("sync trace evidence");
    }
    assert!(std::env::var_os(UPDATE_BASELINE_ENV).is_none());
    let output = Path::new(&std::env::var("VIZIER_CARD_VOCABULARY_TRACE_OUTPUT")
        .expect("trace output required")).to_owned();
    assert!(output.is_dir());
    let root = Path::new(REPOSITORY_ROOT);
    let baseline = load_baseline(root);
    assert_eq!(baseline.schema, 1);
    assert_eq!(baseline.cases.len(), 24);
    let compiler = CasePackCompiler::new().expect("case compiler");
    let pool = vizier_protocol::descriptor_pool();
    let schema = pool.all_messages().map(|message| {
        let fields = message.fields().map(|field| {
            let kind = field.kind();
            serde_json::json!({"number": field.number(), "name": field.name(),
                "message": kind.as_message().map(|value| value.full_name()),
                "kind": if kind.as_message().is_some() { "message".to_owned() }
                    else if kind.as_enum().is_some() { "enum".to_owned() }
                    else { format!("{kind:?}") },
                "repeated": field.is_list(), "packed": field.is_packed(), "map": field.is_map()})
        }).collect::<Vec<_>>();
        serde_json::json!({"name": message.full_name(), "fields": fields})
    }).collect::<Vec<_>>();
    retain(&output.join("wire-schema.json"), &serde_json::to_vec(&schema).expect("schema JSON"));
    let cases = baseline.cases.iter().enumerate().map(|(number, expected)| {
        let source = std::fs::read_to_string(root.join(&expected.case)).expect("case source");
        let parsed = parse_input(&source, &expected.case).expect("parse case");
        let pack = compiler.compile_with_overlay_hash(&parsed.definitions, &parsed.overlay_hash)
            .expect("compile exact production overlay");
        let names = pack.catalog().registries.card_names.entries().iter().enumerate()
            .map(|(index, value)| serde_json::json!({"index": index,
                "external_id": value.external_id, "schema_version": value.schema_version}))
            .collect::<Vec<_>>();
        let cards = pack.catalog().cards.iter().map(|card| serde_json::json!({
            "index": card.id.index(), "oracle_id": card.oracle_id,
            "name_index": card.name.index()})).collect::<Vec<_>>();
        let input = elaborate_input(parsed, &pack).expect("elaborate case");
        let fixture = build_fixture(&input, pack).expect("build fixture");
        let executed = execute_fixture(fixture, &input).expect("execute fixture");
        assert_eq!(executed.report.category, CaseCategory::Legal);
        let engine = &executed.fixture.engine;
        let record = engine.serialization_record();
        assert_eq!(MagicEngine::production_replay(record.initial_state.clone(), &record.batches)
            .expect("original production replay"), record.state);
        let prefix = format!("case-{number:02}");
        retain(&output.join(format!("{prefix}-replay.bin")),
            &vizier_magic_wire::encode_replay_bytes(&record.initial_state, &record.batches));
        let mut replayed = record.initial_state.clone();
        let mut boundaries = Vec::new();
        retain(&output.join(format!("{prefix}-state-0000.bin")),
            &vizier_magic_wire::encode_snapshot_bytes(&replayed));
        for (index, batch) in record.batches.iter().enumerate() {
            vizier_magic::state::apply_committed_batch(&mut replayed, &batch.events)
                .expect("replay exact original event payload");
            assert_eq!(replayed.canonical_hash(), batch.state_hash);
            assert_eq!(replayed.event_chain_hash(), batch.event_chain_hash);
            let name = format!("{prefix}-state-{:04}.bin", index + 1);
            retain(&output.join(&name), &vizier_magic_wire::encode_snapshot_bytes(&replayed));
            boundaries.push(serde_json::json!({"snapshot": name,
                "state_hash": hex(batch.state_hash), "event_chain_hash": hex(batch.event_chain_hash)}));
        }
        assert_eq!(replayed, record.state);
        serde_json::json!({"case": expected.case, "card": expected.card, "cluster": expected.cluster,
            "command_trace_hash": command_trace_hash(engine),
            "event_chain_hash": hex(record.state.event_chain_hash()),
            "state_hash": hex(record.state.canonical_hash()),
            "replay": format!("{prefix}-replay.bin"), "initial_snapshot": format!("{prefix}-state-0000.bin"),
            "initial_state_hash": hex(record.initial_state.canonical_hash()),
            "initial_event_chain_hash": hex(record.initial_state.event_chain_hash()),
            "boundaries": boundaries, "card_names": names, "cards": cards})
    }).collect::<Vec<_>>();
    retain(&output.join("trace-index.json"), &serde_json::to_vec_pretty(&serde_json::json!({
        "contract": "card-vocabulary-offline-trace-v1", "kind": "offline-evidence-only",
        "cases": cases})).expect("trace JSON"));
}
