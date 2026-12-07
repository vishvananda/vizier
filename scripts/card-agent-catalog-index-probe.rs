// Offline full catalog evidence, including private lookup indexes.
#[test]
fn card_agent_catalog_index_probe() {
    use std::io::Write as _;
    assert!(std::env::var_os(UPDATE_BASELINE_ENV).is_none());
    let output = std::env::var_os("VIZIER_CATALOG_INDEX_OUTPUT").expect("index output");
    let root = Path::new(REPOSITORY_ROOT);
    let baseline = load_baseline(root);
    assert_eq!(baseline.schema, 1);
    assert_eq!(baseline.cases.len(), 24);
    let compiler = CasePackCompiler::new().expect("compiler");
    let cases = baseline.cases.iter().map(|expected| {
        let source = std::fs::read_to_string(root.join(&expected.case)).expect("case");
        let parsed = parse_input(&source, &expected.case).expect("parse");
        let pack = compiler.compile_with_overlay_hash(&parsed.definitions, &parsed.overlay_hash).expect("compile");
        serde_json::json!({"case": expected.case, "card": expected.card, "cluster": expected.cluster,
            "catalog_hash": hex(pack.catalog().canonical_hash()),
            "ruleset_hash": hex(pack.ruleset().hash()),
            "full_catalog": format!("{:?}", pack.catalog())})
    }).collect::<Vec<_>>();
    let bytes = serde_json::to_vec(&serde_json::json!({"contract": "offline-full-catalog-v1", "cases": cases})).unwrap();
    let mut file = std::fs::OpenOptions::new().create_new(true).write(true).open(output).unwrap();
    file.write_all(&bytes).unwrap();
    file.sync_all().unwrap();
}
