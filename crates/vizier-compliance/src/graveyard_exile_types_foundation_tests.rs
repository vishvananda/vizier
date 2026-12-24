//! Printed instant-or-sorcery graveyard payment in both recipients.
#[test]
fn tome_shredder_exiles_either_printed_card_type() {
    let template = r#"compliance = 3;
id = "foundation.graveyard-exile-types";
case = "Tome Shredder's graveyard cost";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["boundary:recipient-root-order"];
state {
  player A { life = 20; }
  card "Tome Shredder" as $source { owner = A; controller = A; zone = battlefield; }
  card "CARD" as $food { owner = A; zone = A.graveyard; }
}
actions { A activate $source ability printed 2 choosing { exile = $food; }; }
"#;
    let cases = ["Lightning Bolt", "Divination"].map(|name| template.replace("CARD", name));
    let oracle = include_str!("testdata/graveyard-exile-types.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let sources = cases.iter().map(String::as_bytes).collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle).unwrap();
    for case in &cases {
        let results = [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ]
        .map(|path| run(case.as_bytes(), "Tome Shredder", path));
        for result in &results {
            assert_eq!(
                result.code,
                0,
                "{}",
                String::from_utf8_lossy(&result.output)
            );
            let output = String::from_utf8_lossy(&result.output);
            for fact in ["$food.zone = exile;", "$source.counter[\"+1/+1\"] = 1;"] {
                assert!(
                    crate::player_view_retained_cost_tests::private_fact_matches(&output, fact),
                    "missing {fact}: {output}"
                );
            }
        }
        assert_eq!(results[0].output, results[1].output);
    }
}
