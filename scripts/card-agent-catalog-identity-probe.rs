// Trusted catalog identity exporter. No baseline-writing entrypoint.
#[test]
fn catalog_identity_publication_probe() {
    assert!(std::env::var_os(UPDATE_BASELINE_ENV).is_none());
    let root = Path::new(REPOSITORY_ROOT);
    let baseline = load_baseline(root);
    let compiler = CasePackCompiler::new().unwrap();
    let cases: Vec<_> = baseline
        .cases
        .iter()
        .map(|expected| catalog_probe_case(root, &compiler, expected))
        .collect();
    let report = serde_json::json!({"contract": "card-catalog-identity-probe-v1", "schema": catalog_probe_schema(), "baseline": baseline, "cases": cases});
    let path = std::env::var_os("VIZIER_CATALOG_IDENTITY_PROBE_OUTPUT").unwrap();
    use std::io::Write as _;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .unwrap();
    file.write_all(&serde_json::to_vec(&report).unwrap())
        .unwrap();
    file.sync_all().unwrap();
}

fn catalog_probe_schema() -> serde_json::Value {
    let pool = vizier_protocol::descriptor_pool();
    let messages: serde_json::Map<_, _> = pool.all_messages().map(|message| {
        let fields: serde_json::Map<_, _> = message.fields().map(|field| {
            let type_name = field.field_descriptor_proto().type_name.as_deref().unwrap_or("").trim_start_matches('.');
            (field.json_name().to_owned(), serde_json::json!({
                "message": pool.get_message_by_name(type_name).map(|m| m.full_name().to_owned()),
                "list": field.is_list(), "map": field.is_map(), "number": field.number(),
            }))
        }).collect();
        (message.full_name().to_owned(), serde_json::Value::Object(fields))
    }).collect();
    serde_json::Value::Object(messages)
}

fn catalog_probe_json<M: prost::Message + Default>(name: &str, message: &M) -> serde_json::Value {
    let text = vizier_protocol::serialize_proto_json(name, message).unwrap();
    let recovered: M = vizier_protocol::deserialize_proto_json(name, &text).unwrap();
    assert_eq!(
        prost::Message::encode_to_vec(message),
        recovered.encode_to_vec(),
        "lossless complete ProtoJSON"
    );
    serde_json::from_str(&text).unwrap()
}

fn catalog_probe_snapshot(
    state: &vizier_magic::MagicState,
    pack: &vizier_magic::CardPack,
) -> serde_json::Value {
    let bytes = vizier_magic_wire::encode_snapshot_bytes(state);
    let decoded = vizier_magic_wire::decode_snapshot_bytes(&bytes, pack).unwrap();
    assert_eq!(state.serialization_record(), decoded.serialization_record());
    let message: vizier_protocol::vizier::mtg::v2::MagicStateSnapshot =
        prost::Message::decode(bytes.as_slice()).unwrap();
    catalog_probe_json("vizier.mtg.v2.MagicStateSnapshot", &message)
}

fn catalog_probe_case(
    root: &Path,
    compiler: &CasePackCompiler,
    expected: &CaseHash,
) -> serde_json::Value {
    let source = std::fs::read_to_string(root.join(&expected.case)).unwrap();
    let parsed = parse_input(&source, &expected.case).unwrap();
    let pack = compiler
        .compile_with_overlay_hash(&parsed.definitions, &parsed.overlay_hash)
        .unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack.clone()).unwrap();
    let executed = execute_fixture(fixture, &input).unwrap();
    assert_eq!(executed.report.category, CaseCategory::Legal);
    let engine = &executed.fixture.engine;
    let record = engine.serialization_record();
    let replayed =
        MagicEngine::production_replay(record.initial_state.clone(), engine.batches()).unwrap();
    assert_eq!(
        replayed.serialization_record(),
        engine.state().serialization_record()
    );
    let mut state = record.initial_state.clone();
    let mut boundaries = vec![catalog_probe_snapshot(&state, &pack)];
    let batches: Vec<_> = engine
        .batches()
        .iter()
        .map(|batch| {
            vizier_magic::state::apply_committed_batch(&mut state, &batch.events).unwrap();
            assert_eq!(state.event_chain_hash(), batch.event_chain_hash);
            assert_eq!(state.canonical_hash(), batch.state_hash);
            boundaries.push(catalog_probe_snapshot(&state, &pack));
            catalog_probe_json(
                "vizier.mtg.v2.CommittedBatch",
                &vizier_magic_wire::encode_committed_batch(batch),
            )
        })
        .collect();
    serde_json::json!({
        "case": expected.case, "card": expected.card, "cluster": expected.cluster,
        "command_trace_hash": command_trace_hash(engine),
        "event_chain_hash": hex(engine.state().event_chain_hash()), "state_hash": hex(engine.state().canonical_hash()),
        "baseline": {"command_trace_hash":expected.command_trace_hash,"event_chain_hash":expected.event_chain_hash,"state_hash":expected.state_hash},
        "catalog": catalog_correspondence_export(&pack),
        "boundaries": boundaries, "batches": batches,
    })
}
