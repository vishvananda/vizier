// Trusted native common-namespace replay. Never writes a fixture/baseline.
#[test]
fn catalog_common_namespace_replay() {
    assert!(std::env::var_os(UPDATE_BASELINE_ENV).is_none());
    let path = std::env::var_os("VIZIER_CATALOG_COMMON_INPUT").unwrap();
    let value: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(value["contract"], "card-catalog-common-replay-v1");
    let root = Path::new(REPOSITORY_ROOT);
    let baseline = load_baseline(root);
    let compiler = CasePackCompiler::new().unwrap();
    let cases = value["cases"].as_array().unwrap();
    assert_eq!(cases.len(), baseline.cases.len());
    let mut ledger = Vec::new();
    let mut boundaries = 0;
    let mut batches = 0;
    for (expected, case) in baseline.cases.iter().zip(cases) {
        assert_eq!(case["case"], expected.case);
        let parsed = parse_input(
            &std::fs::read_to_string(root.join(&expected.case)).unwrap(),
            &expected.case,
        )
        .unwrap();
        let pack = compiler
            .compile_with_overlay_hash(&parsed.definitions, &parsed.overlay_hash)
            .unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let fixture = build_fixture(&input, pack.clone()).unwrap();
        let initial = fixture.engine.serialization_record().initial_state;
        let mut state = initial.clone();
        let base_states = case["base"]["boundaries"].as_array().unwrap();
        let common_states = case["translated"]["boundaries"].as_array().unwrap();
        let base_batches = case["base"]["batches"].as_array().unwrap();
        let common_batches = case["translated"]["batches"].as_array().unwrap();
        assert_eq!(base_states.len(), common_states.len());
        assert_eq!(base_batches.len(), common_batches.len());
        assert_eq!(base_states.len(), base_batches.len() + 1);
        let mut normalized_batches = Vec::new();
        let mut state_ledger = vec![
            serde_json::json!({"state_hash":hex(state.canonical_hash()), "event_chain_hash":hex(state.event_chain_hash())}),
        ];
        common_snapshot(&state, &pack, &base_states[0], &common_states[0], true);
        boundaries += 1;
        for (index, (base, translated)) in base_batches.iter().zip(common_batches).enumerate() {
            let decode = |value: &serde_json::Value| {
                let message = vizier_protocol::deserialize_proto_json::<
                    vizier_protocol::vizier::mtg::v2::CommittedBatch,
                >("vizier.mtg.v2.CommittedBatch", &value.to_string())
                .unwrap();
                vizier_magic_wire::decode_committed_batch(message, state.header().match_id).unwrap()
            };
            let expected_batch = decode(base);
            let mut common = decode(translated);
            assert_eq!(
                common.events, expected_batch.events,
                "complete typed events differ: {}",
                expected.case
            );
            vizier_magic::state::apply_committed_batch(&mut state, &common.events).unwrap();
            // Only derived values are recomputed, through the native reducer.
            // Every batch field, event payload, and ordering remains compared.
            common.state_hash = state.canonical_hash();
            common.event_chain_hash = state.event_chain_hash();
            assert_eq!(
                common, expected_batch,
                "native common batch differs: {}",
                expected.case
            );
            common_snapshot(
                &state,
                &pack,
                &base_states[index + 1],
                &common_states[index + 1],
                false,
            );
            state_ledger.push(serde_json::json!({"state_hash":hex(state.canonical_hash()), "event_chain_hash":hex(state.event_chain_hash())}));
            normalized_batches.push(common);
            boundaries += 1;
            batches += 1;
        }
        let replay = MagicEngine::production_replay(initial, &normalized_batches).unwrap();
        assert_eq!(replay.serialization_record(), state.serialization_record());
        assert_eq!(hex(state.canonical_hash()), expected.state_hash);
        assert_eq!(hex(state.event_chain_hash()), expected.event_chain_hash);
        ledger.push(serde_json::json!({"case":expected.case,"boundaries":state_ledger}));
    }
    let result = serde_json::json!({"contract":"card-catalog-common-replay-v1", "status":"passed",
        "cases":cases.len(), "boundaries":boundaries, "batches":batches, "ledger":ledger});
    let output = std::env::var_os("VIZIER_CATALOG_COMMON_OUTPUT").unwrap();
    use std::io::Write as _;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .unwrap();
    file.write_all(&serde_json::to_vec(&result).unwrap())
        .unwrap();
    file.sync_all().unwrap();
}

fn common_snapshot(
    state: &vizier_magic::MagicState,
    pack: &vizier_magic::CardPack,
    base: &serde_json::Value,
    translated: &serde_json::Value,
    initial: bool,
) {
    let bytes = vizier_magic_wire::encode_snapshot_bytes(state);
    let actual: vizier_protocol::vizier::mtg::v2::MagicStateSnapshot =
        prost::Message::decode(bytes.as_slice()).unwrap();
    let expected = vizier_protocol::deserialize_proto_json::<
        vizier_protocol::vizier::mtg::v2::MagicStateSnapshot,
    >("vizier.mtg.v2.MagicStateSnapshot", &base.to_string())
    .unwrap();
    assert_eq!(
        actual, expected,
        "complete native snapshot differs from retained base"
    );
    let mut common = vizier_protocol::deserialize_proto_json::<
        vizier_protocol::vizier::mtg::v2::MagicStateSnapshot,
    >("vizier.mtg.v2.MagicStateSnapshot", &translated.to_string())
    .unwrap();
    let header = common.header.as_mut().unwrap();
    let expected_header = actual.header.as_ref().unwrap();
    header.cardpack_hash = expected_header.cardpack_hash.clone();
    header.ruleset_hash = expected_header.ruleset_hash.clone();
    if initial {
        assert_eq!(
            common.event_chain_hash, actual.event_chain_hash,
            "unproven initial chain"
        );
    }
    common.event_chain_hash = actual.event_chain_hash.clone();
    common.state_hash = actual.state_hash.clone();
    assert_eq!(
        common, actual,
        "complete translated snapshot differs beyond derived hashes"
    );
    let round_trip = vizier_magic_wire::decode_snapshot_bytes(&common.encode_to_vec(), pack).unwrap();
    assert_eq!(
        round_trip.serialization_record(),
        state.serialization_record()
    );
}
