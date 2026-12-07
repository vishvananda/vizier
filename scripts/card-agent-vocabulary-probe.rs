// Diagnostic only: append to the exact characterization test module in a
// disposable worktree. This exporter does not update or approve any baseline.
#[test]
fn card_agent_vocabulary_probe() {
    use std::io::Write as _;
    assert!(std::env::var_os(UPDATE_BASELINE_ENV).is_none());
    let output = std::env::var_os("VIZIER_CARD_VOCABULARY_PROBE_OUTPUT")
        .expect("diagnostic output required");
    let root = Path::new(REPOSITORY_ROOT);
    let baseline = load_baseline(root);
    assert_eq!(baseline.schema, 1);
    assert_eq!(baseline.cases.len(), 24);
    let compiler = CasePackCompiler::new().expect("case compiler");
    let cases = baseline.cases.iter().map(|expected| {
        let source = std::fs::read_to_string(root.join(&expected.case)).expect("case source");
        let parsed = parse_input(&source, &expected.case).expect("parse case");
        let pack = compiler.compile_with_overlay_hash(&parsed.definitions, &parsed.overlay_hash)
            .expect("compile exact production overlay");
        let rules = pack.ruleset();
        let semantics = rules.semantics().iter().map(|entry| serde_json::json!({
            "namespace": format!("{:?}", entry.namespace),
            "external_id": entry.external_id,
            "schema_version": entry.schema_version,
            "content_hash": hex(entry.content_hash),
            "required_capabilities": entry.required_capabilities.iter()
                .map(|value| format!("{value:?}")).collect::<Vec<_>>(),
        })).collect::<Vec<_>>();
        let natives = rules.native_registry().iter().map(|(id, entry)| serde_json::json!({
            "operation_id": id,
            "inputs": entry.inputs.iter().map(|value| format!("{value:?}")).collect::<Vec<_>>(),
            "output": entry.output.map(|value| format!("{value:?}")),
            "capability": format!("{:?}", entry.capability),
            "required_capabilities": entry.required_capabilities.iter()
                .map(|value| format!("{value:?}")).collect::<Vec<_>>(),
            "semantic_version": entry.semantic_version,
            "provenance": entry.provenance,
            "allowed_program_kinds": entry.allowed_program_kinds.iter()
                .map(|value| format!("{value:?}")).collect::<Vec<_>>(),
            "allowed_queries": entry.allowed_queries.iter()
                .map(|value| format!("{value:?}")).collect::<Vec<_>>(),
            "allowed_proposals": entry.allowed_proposals.iter()
                .map(|value| format!("{value:?}")).collect::<Vec<_>>(),
            "visibility": format!("{:?}", entry.visibility),
            "suspension": format!("{:?}", entry.suspension),
            "base_work": entry.base_work,
            "per_item_work": entry.per_item_work,
            "codec_version": entry.codec_version,
        })).collect::<Vec<_>>();
        serde_json::json!({
            "case": expected.case, "cluster": expected.cluster, "card": expected.card,
            "cardpack_hash": hex(pack.canonical_hash()), "ruleset_hash": hex(rules.hash()),
            "ruleset_version": rules.version(), "semantics": semantics, "natives": natives,
            "capabilities": rules.capabilities().iter()
                .map(|value| format!("{value:?}")).collect::<Vec<_>>(),
        })
    }).collect::<Vec<_>>();
    let report = serde_json::json!({
        "contract": "card-vocabulary-diagnostic-v1",
        "acceptance": false,
        "enum_encoding": "rust-debug-labels-diagnostic-only",
        "cases": cases,
    });
    let mut bytes = serde_json::to_vec_pretty(&report).expect("serialize diagnostic");
    bytes.push(b'\n');
    let mut file = std::fs::OpenOptions::new().create_new(true).write(true)
        .open(output).expect("create new diagnostic");
    file.write_all(&bytes).expect("write diagnostic");
    file.sync_all().expect("sync diagnostic");
}
