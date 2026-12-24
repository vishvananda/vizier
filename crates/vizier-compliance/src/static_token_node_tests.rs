use crate::player_view_retained_cost_tests::native_case;

#[test]
fn printed_token_static_selector_matches_both_recipients() {
    use crate::ExecutionPath;
    let source = include_bytes!("testdata/phantom-general-token-static.mtg");
    let cards = [
        serde_json::json!({"oracle_id":"b800c3e5-4ed9-4603-a987-d830e90cf25e","name":"Phantom General","layout":"normal","mana_cost":"{3}{W}","type_line":"Creature — Spirit Soldier","oracle_text":"Creature tokens you control get +1/+1.","power":"2","toughness":"3","keywords":[]}),
        serde_json::json!({"oracle_id":"32c10a3e-85b0-49af-9b23-81d0b7e407df","name":"Balduvian Bears","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2","keywords":[]}),
        serde_json::json!({"oracle_id":"5b2364d7-a811-4595-a1b4-224c70555ffa","name":"Raise the Alarm","layout":"normal","mana_cost":"{1}{W}","type_line":"Instant","oracle_text":"Create two 1/1 white Soldier creature tokens.","keywords":[]}),
    ].into_iter().map(|card| serde_json::from_value(card).unwrap()).collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&[source], &cards).unwrap();
    let native = run(
        native_case(source).as_bytes(),
        "Phantom General",
        ExecutionPath::Native,
    );
    let recipient = run(source, "Phantom General", ExecutionPath::PlayerView);
    for outcome in [&native, &recipient] {
        assert_eq!(
            outcome.code,
            0,
            "{}",
            String::from_utf8_lossy(&outcome.output)
        );
    }
    assert_eq!(native.output, recipient.output);
    let observation = std::str::from_utf8(&native.output).unwrap();
    for fact in include_str!("testdata/phantom-general-token-static.check")
        .lines()
        .skip(1)
    {
        assert!(
            crate::player_view_retained_cost_tests::private_fact_matches(observation, fact),
            "{fact}\n{observation}"
        );
    }
}
