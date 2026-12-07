// Complete catalog graph evidence for offline CardDefinitionId investigation.
// Debug bodies are retained evidence, never a portable acceptance contract.
#[test]
fn card_agent_card_embedding_probe() {
    use std::io::Write as _;
    assert!(std::env::var_os(UPDATE_BASELINE_ENV).is_none());
    let output = std::env::var_os("VIZIER_CARD_EMBEDDING_OUTPUT").expect("catalog destination");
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
        let catalog = pack.catalog();
        let cards = catalog.cards.iter().map(|value| {
            // Adding a CardDefinition field makes this trusted export fail to compile.
            let vizier_content_magic::CardDefinition {id, oracle_id, original_set_codes, name, layout, faces,
                default_face, color_identity, color_identity_is_explicit, produced_mana, components,
                printing, keywords, deck_restrictions, casting_restrictions} = value;
            serde_json::json!({"index": id.index(), "oracle_id": oracle_id,
                "original_set_codes": format!("{original_set_codes:?}"), "name": name.index(),
                "layout": format!("{layout:?}"), "faces": faces.iter().map(|id| id.index()).collect::<Vec<_>>(),
                "default_face": default_face.index(), "color_identity": format!("{color_identity:?}"),
                "color_identity_is_explicit": color_identity_is_explicit,
                "produced_mana": format!("{produced_mana:?}"),
                "components": components.iter().map(|id| id.index()).collect::<Vec<_>>(),
                "printing": printing.index(), "keywords": keywords.iter().map(|id| id.index()).collect::<Vec<_>>(),
                "deck_restrictions": format!("{deck_restrictions:?}"),
                "casting_restrictions": format!("{casting_restrictions:?}"), "complete_debug": format!("{value:?}")})
        }).collect::<Vec<_>>();
        let faces = catalog.faces.iter().map(|value| serde_json::json!({
            "index": value.id.index(), "card": value.card.index(), "name": value.name.index(),
            "mana_cost": value.mana_cost.index(), "abilities": value.abilities.iter().map(|id| id.index()).collect::<Vec<_>>(),
            "complete_debug": format!("{value:?}")})).collect::<Vec<_>>();
        let abilities = catalog.abilities.iter().map(|value| serde_json::json!({
            "index": value.id.index(), "owner": format!("{:?}", value.owner), "ordinal": value.ordinal,
            "complete_debug": format!("{value:?}")})).collect::<Vec<_>>();
        // Export entire tables, not only the direct card edges. Indirect links in
        // abilities/programs must be resolved before any semantic embedding claim.
        serde_json::json!({"case": expected.case, "card": expected.card, "cluster": expected.cluster,
            "ruleset_hash": hex(pack.ruleset().hash()), "cardpack_hash": hex(pack.canonical_hash()),
            "catalog_hash": hex(catalog.canonical_hash()), "registry_hash": hex(catalog.registry_hash()),
            "cards": cards, "faces": faces, "abilities": abilities,
            "tokens": catalog.tokens.iter().map(|value| format!("{value:?}")).collect::<Vec<_>>(),
            "costs": catalog.costs.iter().map(|value| format!("{value:?}")).collect::<Vec<_>>(),
            "programs": catalog.programs.iter().map(|value| format!("{value:?}")).collect::<Vec<_>>(),
            "components": catalog.components.iter().map(|value| format!("{value:?}")).collect::<Vec<_>>(),
            "printings": catalog.printings.iter().map(|value| format!("{value:?}")).collect::<Vec<_>>(),
            "registries": format!("{:?}", catalog.registries),
            "ruleset": format!("{:?}", pack.ruleset()),
        })
    }).collect::<Vec<_>>();
    let bytes = serde_json::to_vec_pretty(&serde_json::json!({
        "contract": "card-catalog-embedding-evidence-v1", "kind": "offline-evidence-only",
        "body_encoding": "complete-rust-debug-not-a-portable-proof", "cases": cases,
    })).expect("catalog export JSON");
    let mut file = std::fs::OpenOptions::new().create_new(true).write(true).open(output)
        .expect("create new catalog export");
    file.write_all(&bytes).expect("write catalog export");
    file.sync_all().expect("sync catalog export");
}
