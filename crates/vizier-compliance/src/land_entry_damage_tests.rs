//! Land entry reuses source-entry triggers and the shared damage primitive.
//! Paired execution exercises both recipients and wire checkpoints at target
//! announcement and resolution using the existing target/damage vocabulary.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

fn run_path(source: &str, expected: CaseCategory, path: ExecutionPath) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let parsed = parse_input(source, "land-entry-damage.mtg").unwrap();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&["Plains", "Island", "Swamp", "Mountain", "Forest"])
            .unwrap()
    });
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result =
        execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path).unwrap();
    assert_eq!(result.report.category, expected, "{:?}", result.report);
    if expected == CaseCategory::Legal {
        assert!(result.report.replay_checked);
    }
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn run(source: &str, expected: CaseCategory) -> String {
    let native = run_path(source, expected, ExecutionPath::Native);
    let recipient = run_path(source, expected, ExecutionPath::PlayerView);
    assert_eq!(native, recipient);
    native
}

fn land_play_captures_target_choice_across_checkpoints() {
    let source = include_str!("testdata/land-entry-damage-original-player.mtg");
    let observed = run(source, CaseCategory::Legal);
    for fact in [
        "B.life = 18;",
        "$source.tapped = true;",
        "$payment.zone = A.graveyard;",
        "stack.objects = [];",
    ] {
        assert!(observed.contains(fact), "{fact}: {observed}");
    }
}

fn land_entry_damage_refuses_invalid_targets() {
    for source in [
        include_str!("testdata/land-entry-damage-original-rejects-self.mtg"),
        include_str!("testdata/land-entry-damage-original-rejects-creature.mtg"),
    ] {
        run(source, CaseCategory::Illegal);
    }
}

fn land_entry_player_and_permanent_targets_agree_through_views() {
    for (source, fact) in [
        (
            include_str!("testdata/land-entry-damage-original-planeswalker.mtg"),
            "$walker.counter[\"loyalty\"] = 4;",
        ),
        (
            include_str!("testdata/land-entry-damage-original-any-target.mtg"),
            include_str!("testdata/land-entry-damage-original-any-target.check"),
        ),
        (
            include_str!("testdata/land-entry-damage-original-creature.mtg"),
            include_str!("testdata/land-entry-damage-original-creature.check"),
        ),
    ] {
        let observed = run(source, CaseCategory::Legal);
        for expected in fact
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with("//") && *line != "legal;")
        {
            assert!(
                observed.lines().any(|actual| actual == expected),
                "{expected}: {observed}"
            );
        }
    }
}

fn land_entry_controller_and_source_filters_agree_through_views() {
    for (source, fact) in [
        (
            include_str!("testdata/land-entry-damage-original-opponent.mtg"),
            "B.life = 19;",
        ),
        (
            include_str!("testdata/land-entry-damage-original-near-miss.mtg"),
            "B.life = 20;",
        ),
    ] {
        let observed = run(source, CaseCategory::Legal);
        assert!(observed.contains(fact), "{fact}: {observed}");
    }
}

#[test]
fn land_entry_damage_covers_target_domains_and_replay() {
    land_play_captures_target_choice_across_checkpoints();
    land_entry_damage_refuses_invalid_targets();
    land_entry_player_and_permanent_targets_agree_through_views();
    land_entry_controller_and_source_filters_agree_through_views();
}
