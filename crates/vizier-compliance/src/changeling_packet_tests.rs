use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, parse_input,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const FIRE: &str = include_str!("../../../compliance/cases/sets/LRW/fire-belly-changeling.mtg");
const MASCOT: &str = include_str!("testdata/three-tree-mascot-original.mtg");
const CORE: &str = include_str!("../../../compliance/cases/sets/ECL/firdoch-core.mtg");
// This private input retains the color-parameterized flash consumer used by
// the end-step proof; the public set case exercises the printed consumer.
const CORE_COLOR_ROOT: &str = include_str!("testdata/firdoch-core-color-root-original.mtg");
const SPIKE: &str = include_str!("../../../compliance/cases/sets/MOR/war-spike-changeling.mtg");
const BOUGHS: &str = include_str!("../../../compliance/cases/sets/MH1/birthing-boughs.mtg");
const ANIMATION: &str = include_str!(
    "../../../compliance/cases/foundation/05-effects/artifact-creature-animation-retains-types.mtg"
);
const SINGLE_SUBTYPE_ANIMATION: &str =
    include_str!("testdata/artifact-creature-animation-single-subtype.mtg");

fn compiler() -> CasePackCompiler {
    // Share only immutable production content. Every color, rejected prefix,
    // expiration and replay still compiles its own overlay and fresh fixture.
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER
        .get_or_init(|| {
            CasePackCompiler::for_named_cards(&[
                "Fire-Belly Changeling",
                "Three Tree Mascot",
                "Firdoch Core",
                "War-Spike Changeling",
                "Birthing Boughs",
                "Plains",
                "Island",
                "Swamp",
                "Mountain",
                "Forest",
            ])
            .expect("changeling production fixture compiler")
        })
        .clone()
}

fn run(compiler: &CasePackCompiler, source: &str, names: &[&str]) -> ExecutedFixture {
    let parsed = parse_input(source, "changeling-packet.mtg").unwrap();
    let names = names
        .iter()
        .map(|name| (*name).to_owned())
        .collect::<Vec<_>>();
    let pack = compiler
        .compile_fixture_with_candidates(&parsed, &names)
        .unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let executed = execute_fixture(fixture, &input).unwrap();
    // Illegal observations contain only a diagnostic. Verify that setup and
    // all earlier paid activations committed before the final rejection.
    assert_eq!(
        executed.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        executed.report
    );
    let prior = executed.report.outcomes.len().saturating_sub(1);
    assert!(
        executed.report.outcomes[..prior]
            .iter()
            .all(|outcome| { outcome.result() == proto::ActionResult::Committed })
    );
    if executed.report.category == CaseCategory::Legal {
        assert!(executed.report.replay_checked);
    }
    executed
}

fn legal(executed: &ExecutedFixture) {
    assert_eq!(
        executed.report.category,
        CaseCategory::Legal,
        "{:?}",
        executed.report
    );
}

fn ending(source: &str) -> String {
    source.replace("state {", "state {\n  turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }\n  priority { holder = A; started_with = A; passed = []; }")
}

fn stats(executed: &ExecutedFixture, alias: &str) -> (Option<i64>, Option<i64>) {
    let current = executed
        .fixture
        .engine
        .current_characteristics(executed.fixture.objects[alias])
        .unwrap();
    (
        current.power.map(vizier_core::CheckedI64::get),
        current.toughness.map(vizier_core::CheckedI64::get),
    )
}

pub(crate) fn fire_belly_rejects_only_the_third_paid_activation() {
    let compiler = compiler();
    let executed = run(&compiler, FIRE, &["Fire-Belly Changeling"]);
    assert_eq!(executed.report.category, CaseCategory::Illegal);
    assert_eq!(stats(&executed, "firebelly"), (Some(3), Some(1)));
    changeling(&executed, "firebelly");
    let prefix = format!(
        "{}}}\n",
        FIRE.rsplit_once("  A activate $firebelly ability printed 2;")
            .unwrap()
            .0
    );
    let executed = run(&compiler, &prefix, &["Fire-Belly Changeling"]);
    legal(&executed);
    assert_eq!(stats(&executed, "firebelly"), (Some(3), Some(1)));
    changeling(&executed, "firebelly");
}

pub(crate) fn fire_belly_pump_expires_and_limit_resets_on_the_next_turn() {
    let compiler = compiler();
    let prefix = format!(
        "{}}}\n",
        FIRE.rsplit_once("  A activate $firebelly ability printed 2;")
            .unwrap()
            .0
    );
    let reset = ending(&prefix).replace("state {", "state {\n  card \"Mountain\" as $mountain { owner = A; controller = A; zone = battlefield; }");
    let reset = reset.trim_end().strip_suffix('}').unwrap().to_owned()
        + "  A pass priority;\n  B pass priority;\n  B pass priority;\n  A activate $firebelly ability printed 2;\n}\n";
    let executed = run(&compiler, &reset, &["Fire-Belly Changeling"]);
    legal(&executed);
    assert_eq!(stats(&executed, "firebelly"), (Some(2), Some(1)));
}

fn mascot_pays_color(compiler: &CasePackCompiler, color: &str) {
    let source = MASCOT.replace("green", color);
    let executed = run(compiler, &source, &["Three Tree Mascot"]);
    assert_eq!(executed.report.category, CaseCategory::Illegal);
    let prefix = format!(
        "{}}}\n",
        source.split("  A cast $second_spell;").next().unwrap()
    );
    let executed = run(compiler, &prefix, &["Three Tree Mascot"]);
    legal(&executed);
    permanent(&executed, "first_spell");
    assert_eq!(stats(&executed, "mascot"), (Some(2), Some(1)));
    changeling(&executed, "mascot");
}

fn core_pays_color_and_expires(compiler: &CasePackCompiler, color: &str) {
    // The flash consumer can be cast at end step using each produced color.
    assert!(
        CORE_COLOR_ROOT.contains("toughness = 1;"),
        "flash consumer anchor"
    );
    let source = ending(&CORE_COLOR_ROOT.replace("blue", color).replace(
        "toughness = 1;",
        "toughness = 1; abilities { keyword flash; }",
    ));
    let executed = run(compiler, &source, &["Firdoch Core"]);
    legal(&executed);
    assert_eq!(stats(&executed, "core"), (Some(4), Some(4)));
    let engine = &executed.fixture.engine;
    let kindred = engine
        .card_pack()
        .catalog()
        .registries
        .card_types
        .id_for("Kindred")
        .unwrap();
    assert!(
        engine
            .current_characteristics(executed.fixture.objects["core"])
            .unwrap()
            .type_line
            .card_types
            .contains(&kindred)
    );
    let expired = source.trim_end().strip_suffix('}').unwrap().to_owned()
        + "  checkpoint;\n  A pass priority;\n  B pass priority;\n}\n";
    let executed = run(compiler, &expired, &["Firdoch Core"]);
    legal(&executed);
    assert_eq!(stats(&executed, "core"), (None, None));
    changeling(&executed, "core");
}

pub(crate) fn mascot_pays_all_colors() {
    let compiler = compiler();
    for color in ["white", "blue", "black", "red", "green"] {
        mascot_pays_color(&compiler, color);
    }
}

pub(crate) fn core_pays_all_colors_and_expires() {
    let compiler = compiler();
    let printed = run(&compiler, CORE, &["Firdoch Core"]);
    legal(&printed);
    assert_eq!(stats(&printed, "core"), (Some(4), Some(4)));
    for color in ["white", "blue", "black", "red", "green"] {
        core_pays_color_and_expires(&compiler, color);
    }
}

pub(crate) fn artifact_creature_foundation_retains_prior_types_and_subtypes() {
    let compiler = compiler();
    let prefix = format!(
        "{}}}\n",
        ANIMATION.split("  A pass priority;").next().unwrap()
    );
    let executed = run(&compiler, &prefix, &[]);
    legal(&executed);
    assert_eq!(stats(&executed, "statue"), (Some(4), Some(4)));
    let engine = &executed.fixture.engine;
    let catalog = engine.card_pack().catalog();
    let current = engine
        .current_characteristics(executed.fixture.objects["statue"])
        .unwrap();
    assert!(
        current
            .type_line
            .card_types
            .contains(&catalog.registries.card_types.id_for("Kindred").unwrap())
    );
    assert!(
        current
            .type_line
            .subtypes
            .contains(&catalog.registries.subtypes.id_for("Eldrazi").unwrap())
    );
    let executed = run(&compiler, ANIMATION, &[]);
    legal(&executed);
    assert_eq!(stats(&executed, "statue"), (None, None));
    changeling(&executed, "statue");

    let single_subtype_prefix = format!(
        "{}}}\n",
        SINGLE_SUBTYPE_ANIMATION
            .split("  A pass priority;")
            .next()
            .unwrap()
    );
    for (source, expected) in [
        (single_subtype_prefix.as_str(), "Golem"),
        (SINGLE_SUBTYPE_ANIMATION, "Eldrazi"),
    ] {
        let named = source.replace("4/4 artifact creature", "4/4 Golem artifact creature");
        let executed = run(&compiler, &named, &[]);
        legal(&executed);
        let engine = &executed.fixture.engine;
        let catalog = engine.card_pack().catalog();
        let current = engine
            .current_characteristics(executed.fixture.objects["statue"])
            .unwrap();
        assert!(
            current
                .type_line
                .card_types
                .contains(&catalog.registries.card_types.id_for("Kindred").unwrap())
        );
        assert_eq!(
            current.type_line.subtypes,
            vec![catalog.registries.subtypes.id_for(expected).unwrap()]
        );
    }
}

#[test]
fn unprinted_named_kindred_animation_replaces_only_creature_subtypes() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "artifact-creature-animation-replaces-creature-subtypes",
        include_bytes!("testdata/artifact-creature-animation-replaces-creature-subtypes.mtg"),
        include_str!("testdata/artifact-creature-animation-replaces-creature-subtypes.check"),
    )]);
}

pub(crate) fn war_spike_first_strike_expires_at_cleanup() {
    let compiler = compiler();
    let source = ending(&format!(
        "{}}}\n",
        SPIKE.split("  A attack").next().unwrap()
    ));
    let executed = run(&compiler, &source, &["War-Spike Changeling"]);
    legal(&executed);
    let first_strike = executed
        .fixture
        .engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for("First strike")
        .unwrap();
    assert!(
        executed
            .fixture
            .engine
            .current_characteristics(executed.fixture.objects["spike"])
            .unwrap()
            .keywords
            .contains(&first_strike)
    );
    let expired = source.trim_end().strip_suffix('}').unwrap().to_owned()
        + "  checkpoint;\n  A pass priority;\n  B pass priority;\n}\n";
    let executed = run(&compiler, &expired, &["War-Spike Changeling"]);
    legal(&executed);
    assert!(
        !executed
            .fixture
            .engine
            .current_characteristics(executed.fixture.objects["spike"])
            .unwrap()
            .keywords
            .contains(&first_strike)
    );
}

pub(crate) fn birthing_boughs_requires_four_mana_and_a_fresh_tap() {
    let compiler = compiler();
    let unpaid = BOUGHS.replace("colorless: 4", "colorless: 3");
    assert_eq!(
        run(&compiler, &unpaid, &["Birthing Boughs"])
            .report
            .category,
        CaseCategory::Illegal
    );
    let repeated = BOUGHS
        .replace("colorless: 4", "colorless: 8")
        .trim_end()
        .strip_suffix('}')
        .unwrap()
        .to_owned()
        + "  A activate $boughs ability printed 1 creating $second;\n}\n";
    assert_eq!(
        run(&compiler, &repeated, &["Birthing Boughs"])
            .report
            .category,
        CaseCategory::Illegal
    );
}

fn permanent(executed: &ExecutedFixture, alias: &str) {
    let aliases = crate::observe::live_aliases(&executed.fixture.engine, &executed.lineages);
    assert!(matches!(
        &executed
            .fixture
            .engine
            .state()
            .objects()
            .get(aliases[alias])
            .unwrap()
            .role,
        vizier_magic::state::ObjectRole::Permanent(_)
    ));
}

pub(crate) fn mascot_activation_limit_is_per_object() {
    let compiler = compiler();
    let source = MASCOT.replace("state {", "state {\n  card \"Three Tree Mascot\" as $other { owner = A; controller = A; zone = battlefield; }");
    let executed = run(&compiler, &source, &["Three Tree Mascot"]);
    legal(&executed);
    permanent(&executed, "first_spell");
    permanent(&executed, "second_spell");
}

pub(crate) fn mascot_activation_limit_resets_on_the_opponents_turn() {
    let compiler = compiler();
    let source = ending(MASCOT).replace("toughness = 1;", "toughness = 1; abilities { keyword flash; }")
        .replace("state {", "state {\n  card \"Mountain\" as $mountain { owner = A; controller = A; zone = battlefield; }")
        .replace("  A cast $second_spell;", "  A pass priority;\n  B pass priority;\n  B pass priority;\n  A cast $second_spell;");
    legal(&run(&compiler, &source, &["Three Tree Mascot"]));
}

pub(crate) fn fire_belly_activation_limit_is_per_object() {
    let compiler = compiler();
    let source = FIRE.replace("state {", "state {\n  card \"Fire-Belly Changeling\" as $other { owner = A; controller = A; zone = battlefield; }")
;
    let source = source
        .rsplit_once("  A activate $firebelly ability printed 2;")
        .unwrap()
        .0
        .to_owned()
        + "  A activate $other ability printed 2;\n}\n";
    let executed = run(&compiler, &source, &["Fire-Belly Changeling"]);
    legal(&executed);
    assert_eq!(stats(&executed, "firebelly"), (Some(3), Some(1)));
    changeling(&executed, "firebelly");
    assert_eq!(stats(&executed, "other"), (Some(2), Some(1)));
}

fn changeling(executed: &ExecutedFixture, alias: &str) {
    // Use the independent canonical foundation expectation, including obscure
    // creature types, rather than deriving the expectation from the registry.
    let expected = include_str!(
        "../../../compliance/cases/foundation/05-effects/changeling-every-creature-type.check"
    )
    .lines()
    .find(|line| line.contains(".subtypes = "))
    .unwrap()
    .split_once(" = ")
    .unwrap()
    .1
    .trim_end_matches(';');
    let expected: Vec<String> = serde_json::from_str(expected).unwrap();
    let engine = &executed.fixture.engine;
    let current = engine
        .current_characteristics(executed.fixture.objects[alias])
        .unwrap();
    let actual = current
        .type_line
        .subtypes
        .iter()
        .map(|id| {
            engine
                .card_pack()
                .catalog()
                .registries
                .subtypes
                .get(*id)
                .unwrap()
                .external_id
                .clone()
        })
        .collect::<Vec<_>>();
    assert_eq!(actual, expected);
}
