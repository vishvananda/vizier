fn execute(source: &str, compiler: &crate::CasePackCompiler) -> String {
    let parsed = crate::parse_input(source, "keyword-regression.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let executed = crate::execute_fixture(fixture, &input).unwrap();
    assert_eq!(
        executed.report.category,
        crate::CaseCategory::Legal,
        "outcomes: {:?}; turn: {:?}; priority: {:?}",
        executed.report,
        executed
            .fixture
            .engine
            .project(executed.fixture.engine.players()[0])
            .turn,
        executed
            .fixture
            .engine
            .project(executed.fixture.engine.players()[0])
            .priority,
    );
    crate::serialize_observation(&crate::observe(&executed, &input).unwrap()).unwrap()
}

pub(super) fn deathtouch_mass_damage_selectors_preserve_required_and_excluded_keywords() {
    let compiler = crate::CasePackCompiler::for_named_cards(&[]).unwrap();
    let source = include_str!("testdata/mass-damage-selects-deathtouch-original.mtg");
    let observation = execute(source, &compiler);
    assert!(
        observation.contains("$toucher.damage = 1;"),
        "{observation}"
    );
    assert!(
        observation.contains("$ordinary.damage = 2;"),
        "{observation}"
    );
    let observation = execute(
        &source.replace("abilities { keyword deathtouch; }", ""),
        &compiler,
    );
    assert!(
        observation.contains("$toucher.damage = 2;"),
        "{observation}"
    );
    assert!(
        observation.contains("$ordinary.damage = 2;"),
        "{observation}"
    );
}
