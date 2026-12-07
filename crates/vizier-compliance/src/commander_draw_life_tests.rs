//! Native replay, both recipient wire round trips and independent roots cover
//! the initial state, commander selection and its issued continuation.
fn run_cases(names: &[&str]) {
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Stinging Study",
        "Urza's Bauble",
        "Freyalise, Llanowar's Fury",
        "Murder",
        "Isamaru, Hound of Konda",
        "Kalakscion, Hunger Tyrant",
    ])
    .unwrap();
    for name in names {
        let path = format!(
            "{}/../../compliance/cases/foundation/commander-draw-life/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        let source = std::fs::read_to_string(format!("{path}.mtg")).unwrap();
        let expected = std::fs::read_to_string(format!("{path}.check")).unwrap();
        crate::commander_foundation_tests::run_using(&compiler, &source, &expected);
        let root_source =
            source.replacen("tags = [", "tags = [\"boundary:recipient-root-order\", ", 1);
        crate::commander_foundation_tests::run_using(&compiler, &root_source, &expected);
    }
}

#[test]
fn owned_commander_counts_resolve_for_both_recipients() {
    run_cases(&[
        "battlefield",
        "command",
        "noncreature",
        "stolen",
        "resolution",
    ]);
}

#[test]
fn commander_choices_and_near_misses_rebuild_independently() {
    run_cases(&[
        "choice",
        "choice-large",
        "choice-command",
        "choice-battlefield",
        "near-misses",
    ]);
}

#[test]
fn zero_mana_value_commander_remains_an_exact_paired_proof() {
    let source = include_str!("testdata/commander-draw-life-zero-original.mtg");
    let expected = include_str!("testdata/commander-draw-life-zero-original.check");
    let compiler = crate::CasePackCompiler::for_named_cards(&["Urza's Bauble"]).unwrap();
    crate::commander_foundation_tests::run_using(&compiler, source, expected);
    let root_source = source.replacen("tags = [", "tags = [\"boundary:recipient-root-order\", ", 1);
    crate::commander_foundation_tests::run_using(&compiler, &root_source, expected);
}
