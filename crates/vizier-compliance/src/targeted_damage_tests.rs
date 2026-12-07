//! Counterexamples to the creature target domains in the paired set cases.

const ROAST: &str = include_str!("../../../compliance/cases/sets/DTK/roast.mtg");

fn assert_result(result: &crate::AdapterResult, expected: u8) {
    assert_eq!(
        result.code,
        expected,
        "{}",
        String::from_utf8_lossy(&result.output)
    );
}

/// Keep the real Oracle compiler and engine, with only this fixture's catalog.
fn fixture_session() -> impl FnMut(&[u8], &str) -> crate::AdapterResult {
    let compiler = crate::CasePackCompiler::for_named_cards(&["Mountain"]).unwrap();
    move |source, filename| {
        let source = std::str::from_utf8(source).unwrap();
        let parsed = crate::parse_input(source, filename).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        let fixture = crate::build_fixture(&input, pack).unwrap();
        let executed = crate::execute_fixture(fixture, &input).unwrap();
        match executed.report.category {
            crate::CaseCategory::Illegal => crate::AdapterResult {
                code: 1,
                output: Vec::new(),
            },
            crate::CaseCategory::Legal => crate::AdapterResult {
                code: 0,
                output: crate::serialize_observation(&crate::observe(&executed, &input).unwrap())
                    .unwrap()
                    .into_bytes(),
            },
        }
    }
}

fn rejects_noncreatures(source: &str, run: &mut impl FnMut(&[u8], &str) -> crate::AdapterResult) {
    assert_result(&run(source.as_bytes(), "damage.mtg"), 0);
    let player = source.replace("targeting $target", "targeting B");
    assert_result(&run(player.as_bytes(), "damage.mtg"), 1);
    let artifact = source
        .replace(
            "state {",
            "state { card \"Welding Jar\" as $artifact { owner = B; controller = B; zone = battlefield; }",
        )
        .replace("targeting $target", "targeting $artifact");
    assert_result(&run(artifact.as_bytes(), "damage.mtg"), 1);
}

pub(super) fn creature_damage_target_domains_are_exact() {
    let mut run = fixture_session();
    rejects_noncreatures(ROAST, &mut run);
    let flyer = ROAST.replace("targeting $target", "targeting $flyer");
    assert_result(&run(flyer.as_bytes(), "roast.mtg"), 1);
    for (source, damage) in [
        (
            include_str!("../../../compliance/cases/sets/RIX/bombard.mtg"),
            4,
        ),
        (
            include_str!("../../../compliance/cases/sets/AKH/electrify.mtg"),
            4,
        ),
        (
            include_str!("../../../compliance/cases/sets/GS1/breath-of-fire.mtg"),
            2,
        ),
        (
            include_str!("../../../compliance/cases/sets/GRN/command-the-storm.mtg"),
            5,
        ),
        (
            include_str!("../../../compliance/cases/sets/MSC/concentrated-fire.mtg"),
            5,
        ),
    ] {
        rejects_noncreatures(source, &mut run);
        accepts_flying_creature(source, damage, &mut run);
    }
}

fn accepts_flying_creature(
    source: &str,
    damage: u8,
    run: &mut impl FnMut(&[u8], &str) -> crate::AdapterResult,
) {
    let target = source
        .lines()
        .find(|line| line.contains(" as $target {"))
        .unwrap();
    let flying = source.replacen(
        target,
        "  card \"Goliath Sphinx\" as $target { owner = B; controller = B; zone = battlefield; }",
        1,
    );
    let result = run(flying.as_bytes(), "damage.mtg");
    assert_eq!(
        result.code,
        0,
        "{}",
        String::from_utf8_lossy(&result.output)
    );
    assert!(
        String::from_utf8_lossy(&result.output).contains(&format!("$target.damage = {damage};"))
    );
}
