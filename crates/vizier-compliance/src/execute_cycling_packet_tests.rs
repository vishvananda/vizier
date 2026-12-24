use super::*;

const GLADIATOR: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/sets/ONS/undead-gladiator.mtg"
));
const SPARK: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/sets/SCG/spark-spray.mtg"
));
const RUNE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/sets/USG/rune-of-protection-artifacts.mtg"
));

fn pack(source: &str) -> vizier_magic::CardPack {
    let parsed = parse_input(source, "cycling-packet.mtg").unwrap();
    compile_fixture_pack(&parsed).unwrap()
}

fn execute(source: &str, pack: &vizier_magic::CardPack) -> super::super::ExecutedFixture {
    let parsed = parse_input(source, "cycling-packet.mtg").unwrap();
    let input = elaborate_input(parsed, pack).unwrap();
    let fixture = build_fixture(&input, pack.clone()).unwrap();
    execute_fixture(fixture, &input).unwrap()
}

pub(super) fn graveyard_return_requires_own_upkeep_zone_payment_and_discard() {
    let pack = pack(GLADIATOR);
    let action = "A activate $returned ability printed 1 choosing { discard = $discard; };";
    let source = GLADIATOR.replace("  A activate $cycler ability printed 2;", "");
    assert_eq!(execute(&source, &pack).report.category, CaseCategory::Legal);
    for invalid in [
        source.replace(
            "phase = beginning; step = upkeep;",
            "phase = precombat_main; step = none;",
        ),
        source.replace("active = A", "active = B"),
        source.replace("zone = graveyard", "zone = battlefield"),
        source.replace("zone = graveyard", "zone = hand"),
        source.replace("black: 2, colorless: 2", "colorless: 2"),
        source.replace("black: 2, colorless: 2", "black: 1"),
        source.replace(action, "A activate $returned ability printed 1;"),
    ] {
        let result = execute(&invalid, &pack);
        assert_eq!(result.report.category, CaseCategory::Illegal, "{invalid}");
        assert_eq!(
            result.report.outcomes.len(),
            1,
            "the return itself must fail"
        );
    }
}

pub(super) fn cycling_requires_hand_control_and_colored_payment(
    compiler: &crate::CasePackCompiler,
) {
    let parsed = parse_input(SPARK, "colored-cycling.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let source = format!(
        "{}actions {{ A activate $cycler ability printed 2; }}",
        SPARK.split("actions {").next().unwrap()
    );
    assert_eq!(execute(&source, &pack).report.category, CaseCategory::Legal);
    // Islands give no red mana.
    let no_red = source.replace("card \"Mountain\"", "card \"Island\"");
    assert_ne!(no_red, source);
    for invalid in [
        no_red,
        source.replace(
            "as $cycler { owner = A; controller = A; zone = hand; }",
            "as $cycler { owner = A; controller = A; zone = graveyard; }",
        ),
        source.replace(
            "as $cycler { owner = A; controller = A; zone = hand; }",
            "as $cycler { owner = B; controller = B; zone = hand; }",
        ),
    ] {
        let result = execute(&invalid, &pack);
        assert_eq!(result.report.category, CaseCategory::Illegal, "{invalid}");
        assert_eq!(result.report.outcomes.len(), 1);
    }

    let suns = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/sets/AKH/sweltering-suns.mtg"
    ));
    let parsed = parse_input(suns, "three-mana-cycling.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let source = format!(
        "{}actions {{ A activate $cycler ability printed 2; }}",
        suns.split("actions {").next().unwrap()
    );
    // Cycling costs three: keep two Wastes, then three.
    for (lands, category) in [(2, CaseCategory::Illegal), (3, CaseCategory::Legal)] {
        let variant = source
            .lines()
            .filter(|line| !line.contains("card \"Mountain\""))
            .filter(|line| {
                line.split_once("as $a_wastes_")
                    .and_then(|(_, rest)| rest.split_whitespace().next()?.parse::<usize>().ok())
                    .is_none_or(|index| index <= lands)
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert_ne!(variant, source);
        let result = execute(&variant, &pack);
        assert_eq!(result.report.category, category);
        assert_eq!(result.report.outcomes.len(), 1);
    }
}

pub(super) fn source_prevention_requires_artifact_choice_and_expires_after_cleanup(
    compiler: &crate::CasePackCompiler,
) {
    let parsed = parse_input(RUNE, "source-prevention.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let invalid = format!(
        "{}actions {{ A activate $trans1 ability printed 1 targeting $artifact_source; A activate $rune ability printed 1; A choose for $rune choice 0 = $ordinary_source; }}",
        RUNE.split("actions {").next().unwrap()
    );
    let rejected = execute(&invalid, &pack);
    assert_eq!(rejected.report.category, CaseCategory::Illegal);
    assert_eq!(rejected.report.outcomes.len(), 3);
    assert_eq!(
        rejected.report.diagnostic.as_deref(),
        Some("chosen object is not eligible")
    );
    let control = invalid.replace(
        "choice 0 = $ordinary_source;",
        "choice 0 = $artifact_source; A activate $ordinary_source ability printed 1 choosing { sacrifice = $fuel1; target_group 1 = [A]; };",
    );
    let result = execute(&control, &pack);
    assert_eq!(result.report.category, CaseCategory::Legal);
    assert_eq!(result.report.outcomes.len(), 4);
    let player = result.fixture.players["A"];
    assert_eq!(
        result.fixture.engine.state().root_instance().players[&player]
            .life
            .get(),
        18,
        "choosing an artifact does not prevent an ordinary creature's damage"
    );
    let result = execute(
        &RUNE.replace(
            "  A choose for $rune choice 0",
            "  checkpoint;\n  A choose for $rune choice 0",
        ),
        &pack,
    );
    assert_eq!(result.report.category, CaseCategory::Legal);
    assert!(result.report.replay_checked);
    let view = result.fixture.engine.project(result.fixture.players["A"]);
    assert_eq!(view.turn.active_player, Some(result.fixture.players["B"]));
    assert_eq!(view.turn.step, Some(vizier_magic::state::StepKind::Upkeep));
    assert_eq!(
        view.players
            .iter()
            .find(|p| p.id == result.fixture.players["A"])
            .unwrap()
            .life,
        12
    );
}
