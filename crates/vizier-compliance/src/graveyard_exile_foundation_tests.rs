//! The printed singleton creature exile cost works in both execution paths.
#[test]
fn printed_soul_shepherd_pays_before_its_ability_resolves() {
    let case = include_bytes!("../../../compliance/cases/sets/WTH/soul-shepherd.mtg");
    let oracle = include_str!("testdata/graveyard-exile-foundation.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&[case.as_slice()], &oracle)
            .unwrap();
    let results = [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ]
    .map(|path| run(case, "Soul Shepherd", path));
    for result in &results {
        assert_eq!(
            result.code,
            0,
            "{}",
            String::from_utf8_lossy(&result.output)
        );
        let output = String::from_utf8_lossy(&result.output);
        for fact in include_str!("../../../compliance/cases/sets/WTH/soul-shepherd.check")
            .lines()
            .filter(|line| line.contains(" = "))
        {
            assert!(
                crate::player_view_retained_cost_tests::private_fact_matches(&output, fact.trim()),
                "missing {fact}: {output}"
            );
        }
    }
    assert_eq!(results[0].output, results[1].output);
}
