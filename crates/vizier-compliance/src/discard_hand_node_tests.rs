#[test]
fn discard_hand_activation_matches_native_and_recipient_roots() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "empty",
            include_bytes!("testdata/generic-discard-hand-empty.mtg"),
            include_str!("testdata/generic-discard-hand-empty.check"),
        ),
        (
            "multiple",
            include_bytes!("testdata/generic-discard-hand-multiple.mtg"),
            include_str!("testdata/generic-discard-hand-multiple.check"),
        ),
        (
            "mana source returned to hand",
            include_bytes!("testdata/generic-discard-hand-mana-return.mtg"),
            include_str!("testdata/generic-discard-hand-mana-return.check"),
        ),
    ]);
}

#[test]
fn printed_slate_uses_distinct_native_and_player_view_paths() {
    use crate::ExecutionPath;
    let source = include_bytes!("testdata/printed-slate-discard-hand.mtg");
    let checks = include_str!("testdata/printed-slate-discard-hand.check");
    let card = serde_json::from_value(serde_json::json!({
        "oracle_id":"a07483b4-c04f-42a4-b979-8b77c11fa8f5", "name":"Slate of Ancestry",
        "layout":"normal", "mana_cost":"{4}", "type_line":"Artifact", "keywords":[],
        "oracle_text":"{4}, {T}, Discard your hand: Draw a card for each creature you control."
    }))
    .unwrap();
    let rules = vizier_content_magic::default_ruleset().unwrap();
    let compiler = vizier_content_magic::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, vizier_content_magic::oracle_node::CompilePath::Node);
    result.unwrap();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&[source], &[card]).unwrap();
    let native = run(source, "printed Slate", ExecutionPath::Native);
    let recipient = run(source, "printed Slate", ExecutionPath::PlayerView);
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    assert_eq!(
        recipient.code,
        0,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(native.output, recipient.output);
    let observation = std::str::from_utf8(&native.output).unwrap();
    for fact in checks.lines().skip(1) {
        assert!(
            crate::player_view_retained_cost_tests::private_fact_matches(observation, fact),
            "{fact}\n{observation}"
        );
    }
}
