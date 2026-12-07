//! Living metal uses the existing source selector and controller-turn predicate.
#[test]
fn living_metal_cases_agree_through_serialized_views_and_independent_roots() {
    assert_cases(&[
        "controller-turn",
        "turn-boundary",
        "turn-without-object-change",
        "control-change",
        "ability-removed",
    ]);
}

#[test]
fn distributed_counter_cost_and_resource_cases_agree_through_recipient_paths() {
    assert_cases(&[
        "counter-cost-and-adapt",
        "counter-mana-nonspell",
        "counter-mana-exact-three",
        "counter-mana-exact-one",
        "counter-cost-nonartifact",
        "counter-cost-opponent",
        "counter-cost-insufficient",
        "counter-cost-zero",
        "counter-mana-nonartifact",
    ]);
}

#[test]
fn living_metal_checks_controller_and_zone_even_without_vehicle() {
    assert_fixtures(&[(
        "controller-turn-generic",
        include_bytes!("testdata/living-metal-controller-turn-generic.mtg"),
        include_str!("testdata/living-metal-controller-turn-generic.check"),
    )]);
}

fn assert_cases(slugs: &[&str]) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = slugs
        .iter()
        .map(|slug| {
            let path = root.join(format!(
                "compliance/cases/foundation/05-effects/living-metal-{slug}.mtg"
            ));
            (
                std::fs::read(&path).unwrap(),
                std::fs::read_to_string(path.with_extension("check")).unwrap(),
            )
        })
        .collect::<Vec<_>>();
    let fixtures = cases
        .iter()
        .zip(slugs)
        .map(|((source, check), slug)| (*slug, source.as_slice(), check.as_str()))
        .collect::<Vec<_>>();
    assert_fixtures(&fixtures);
}

fn assert_fixtures(fixtures: &[(&str, &[u8], &str)]) {
    let sources = fixtures
        .iter()
        .map(|(_, source, _)| *source)
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for &(slug, source, check) in fixtures {
        let native = execute(source, "living-metal", crate::ExecutionPath::Native);
        let recipient = execute(source, "living-metal", crate::ExecutionPath::PlayerView);
        for (path, result) in [("native", &native), ("recipient", &recipient)] {
            let output = String::from_utf8_lossy(&result.output);
            let code = u8::from(check.starts_with("illegal;"));
            assert_eq!(result.code, code, "{slug} {path}: {output}");
            if code == 0 {
                assert_facts(&output, check);
            }
        }
        if native.code == 0 {
            assert_eq!(native.output, recipient.output);
        }
    }
}

#[test]
fn jetfire_canonical_oracle_case_agrees_through_both_recipient_paths() {
    let jetfire = serde_json::from_str(include_str!(
        "../../../fixtures/cards/foundation-living-metal-exemplar.jsonl"
    ))
    .unwrap();
    let compiler = crate::CasePackCompiler::for_named_cards_with_sources(
        &[
            "Jetfire, Ingenious Scientist // Jetfire, Air Guardian",
            "Storm Front",
            "Unsummon",
            "Urza's Bauble",
            "Aether Spellbomb",
            "Crystal Ball",
            "Springjaw Trap",
        ],
        &[jetfire],
    )
    .unwrap();
    let source = include_str!(
        "../../../compliance/cases/sets/BOT/jetfire-ingenious-scientist-jetfire-air-guardian.mtg"
    );
    let check = include_str!(
        "../../../compliance/cases/sets/BOT/jetfire-ingenious-scientist-jetfire-air-guardian.check"
    );
    let parsed = crate::parse_input(source, "jetfire-canonical").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let mut outputs = Vec::new();
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
        let result = crate::execute_fixture_with_path(fixture, &input, path).unwrap();
        assert_eq!(
            result.report.category,
            crate::CaseCategory::Legal,
            "{path:?}: {:?}",
            result.report
        );
        assert!(result.report.replay_checked);
        assert_eq!(result.report.outcomes.len(), input.actions.len());
        let output =
            crate::serialize_observation(&crate::observe(&result, &input).unwrap()).unwrap();
        assert_facts(&output, check);
        outputs.push(output);
    }
    assert_eq!(outputs[0], outputs[1]);
}

fn assert_facts(output: &str, check: &str) {
    for expected in check.lines().filter(|line| !line.is_empty()) {
        assert!(output.contains(expected), "missing {expected}: {output}");
    }
}

#[test]
fn partially_spent_counter_mana_keeps_its_restriction_after_source_leaves() {
    assert_cases(&[
        "counter-mana-departed-source-artifact",
        "counter-mana-departed-source-nonartifact",
    ]);
}
