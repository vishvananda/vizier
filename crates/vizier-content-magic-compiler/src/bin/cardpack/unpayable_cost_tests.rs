use vizier_content_magic_compiler::{
    CardSource, CoverageReport, OracleGrammarCompiler, default_ruleset,
};

use super::machine_audit_with_hash;

fn source(oracle_id: &str, name: &str, mana_cost: &str, oracle_text: &str) -> CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": oracle_id, "name": name, "layout": "normal", "mana_cost": mana_cost,
        "type_line": "Instant", "oracle_text": oracle_text,
    }))
    .expect("card source")
}

#[test]
fn unpayable_costs_are_route_b_blockers_clustered_by_symbol_family() {
    let cards = vec![
        source(
            "00000000-0000-4000-8000-00000000c101",
            "Nature's Chant",
            "{1}{G/W}",
            "Destroy target artifact or enchantment.",
        ),
        source(
            "00000000-0000-4000-8000-00000000c102",
            "Generic Chant",
            "{2/W}{2/W}",
            "Destroy target artifact or enchantment.",
        ),
        source(
            "00000000-0000-4000-8000-00000000c103",
            "Dismember",
            "{1}{B/P}{B/P}",
            "Target creature gets -5/-5 until end of turn.",
        ),
        source(
            "00000000-0000-4000-8000-00000000c104",
            "Phyrexian Chant",
            "{G/W/P}",
            "Destroy target artifact or enchantment.",
        ),
    ];
    let grammar = OracleGrammarCompiler::shared().expect("pinned grammar");
    let ruleset = default_ruleset().expect("ruleset");
    let report = CoverageReport::from_cards(cards.iter().map(|source| {
        grammar
            .compile(source, &ruleset)
            .map_or_else(|coverage| *coverage, |card| card.coverage)
    }));
    let audit = serde_json::to_value(machine_audit_with_hash(
        &cards,
        &report,
        &std::collections::BTreeMap::new(),
        OracleGrammarCompiler::compiler_hash().0,
    ))
    .expect("audit JSON");
    assert_eq!(
        audit["status_counts"],
        serde_json::json!({"parsed": 3, "unsupported": 1})
    );
    for (index, name) in [(1, "Generic Chant"), (2, "Nature's Chant")] {
        let hybrid = &audit["cards"][index];
        assert_eq!(hybrid["name"], name);
        assert_eq!(hybrid["status"], "parsed", "{name}");
    }
    let dismember = &audit["cards"][0];
    assert_eq!(dismember["name"], "Dismember");
    assert_eq!(dismember["status"], "parsed");
    let hybrid_phyrexian = &audit["cards"][3];
    assert_eq!(hybrid_phyrexian["name"], "Phyrexian Chant");
    assert_eq!(
        hybrid_phyrexian["blockers"][0]["semantic_fragments"],
        serde_json::json!(["cost:phyrexian"])
    );
    let clusters = audit["semantic_clusters"]
        .as_array()
        .expect("clusters")
        .iter()
        .map(|cluster| {
            (
                cluster["semantic_fragments"].clone(),
                cluster["ability_clauses"].clone(),
                cluster["complete_unlock_count"].clone(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        clusters,
        vec![(
            serde_json::json!(["cost:phyrexian"]),
            serde_json::json!(["phyrexian cost {mana}"]),
            serde_json::json!(1),
        )]
    );
}
