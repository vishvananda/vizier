//! Recipient impact review: these cards compose existing activation, keyword-grant,
//! damage, death-trigger, self-return and resolution-payment shapes. The shared
//! `compiler_activation_limits` and `activation_timing` owners retain the pump contract.
//! Its paired proofs are `foundation.effects.self_pump_twice_each_turn_expires_and_resets`
//! and `foundation.effects.self_pump_twice_each_turn_rejects_third_activation`; the
//! remaining positive/negative proofs are linked from each card's support shard.
//! This is native evidence. Recipient support remains unverified pending an exact
//! report from the unified integration checkout.

use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! source {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}
const CASES: [(&str, &str, &str, bool); 8] = [
    (
        "Wizard Replica",
        "replica",
        include_str!("testdata/sets-MRD-wizard-replica-mutation.mtg"),
        true,
    ),
    (
        "Vein Drinker",
        "drinker",
        include_str!("testdata/sets-ALA-vein-drinker-mutation.mtg"),
        true,
    ),
    (
        "Lantern Spirit",
        "spirit",
        source!("ISD/lantern-spirit"),
        true,
    ),
    (
        "Pestilence Demon",
        "demon",
        include_str!("testdata/sets-ROE-pestilence-demon-mutation.mtg"),
        true,
    ),
    (
        "Glimmering Angel",
        "angel",
        include_str!("testdata/sets-INV-glimmering-angel-mutation.mtg"),
        true,
    ),
    (
        "Advanced Hoverguard",
        "hoverguard",
        include_str!("testdata/sets-5DN-advanced-hoverguard-mutation.mtg"),
        true,
    ),
    ("Pit Imp", "imp", source!("TMP/pit-imp"), false),
    (
        "Phyrexian Battleflies",
        "battleflies",
        source!("INV/phyrexian-battleflies"),
        false,
    ),
];

#[test]
fn unprinted_zero_cost_twice_each_turn_preserves_stack_and_reset() {
    let compiler = compiler();
    let reset = include_str!("testdata/self-pump-twice-expires-and-resets-original.mtg");
    let check = include_str!("testdata/self-pump-twice-expires-and-resets-original.check");
    let (_, output) = run(&compiler, reset, true);
    let expected: Vec<_> = check.lines().skip(1).collect();
    facts(&output, &expected);

    let pending = include_str!("testdata/self-pump-twice-rejects-third-original.mtg");
    let (result, _) = run(&compiler, pending, false);
    let engine = &result.fixture.engine;
    assert_eq!(engine.project(vizier_core::PlayerId(1)).stack.len(), 2);
    let live = crate::observe::live_aliases(engine, &result.lineages);
    let characteristics = engine.current_characteristics(live["source"]).unwrap();
    assert_eq!(characteristics.power.unwrap().get(), 0);
}

fn compiler() -> CasePackCompiler {
    let mut names = CASES.iter().map(|(name, ..)| *name).collect::<Vec<_>>();
    names.extend(["Island", "Swamp", "Mountain", "Forest", "Plains"]);
    CasePackCompiler::for_named_cards(&names).expect("canonical Oracle cards")
}

fn run(compiler: &CasePackCompiler, source: &str, legal: bool) -> (ExecutedFixture, String) {
    let parsed = parse_input(source, "flying-activation-packet.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let result = execute_fixture(fixture, &input).unwrap_or_else(|e| panic!("{e}\n{source}"));
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{:?}\n{source}",
        result.report
    );
    // An earlier setup rejection cannot satisfy a negative fixture.
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{source}"
    );
    let successful = if legal {
        &result.report.outcomes[..]
    } else {
        assert_ne!(result.report.diagnostic.as_deref(), Some("no_priority"));
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        &result.report.outcomes[..input.actions.len() - 1]
    };
    assert!(
        successful.iter().all(|o| matches!(
            o.result(),
            proto::ActionResult::Committed | proto::ActionResult::Suspended
        )),
        "{:?}",
        result.report
    );
    if legal {
        assert!(result.report.replay_checked);
    }
    let output = if result
        .fixture
        .engine
        .project(vizier_core::PlayerId(1))
        .stack
        .is_empty()
    {
        serialize_observation(&observe(&result, &input).unwrap()).unwrap()
    } else {
        String::new()
    };
    (result, output)
}

fn actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{\n{actions}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(output.contains(fact), "missing {fact}\n{output}");
    }
}

pub(crate) fn canonical_cards_keep_flying_and_reject_only_the_third_pump() {
    let compiler = compiler();
    for (_, alias, source, legal) in CASES {
        let parsed = parse_input(source, "packet.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let fixture = build_fixture(&input, pack).unwrap();
        let flying = fixture
            .engine
            .card_pack()
            .catalog()
            .registries
            .keywords
            .id_for("Flying")
            .unwrap();
        assert!(
            fixture
                .engine
                .current_characteristics(fixture.objects[alias])
                .unwrap()
                .keywords
                .contains(&flying)
        );
        let (_, output) = run(&compiler, source, legal);
        if !legal {
            facts(
                &output,
                &[
                    &format!("${alias}.power = 2;"),
                    &format!("${alias}.toughness = 1;"),
                ],
            );
        }
    }
}

pub(crate) fn pump_limits_count_pending_activations_and_reset_per_instance_next_turn() {
    let compiler = compiler();
    let reset = include_str!("testdata/flying-activation-reset-original.mtg");
    for (name, alias, source, _) in &CASES[6..] {
        let two = format!(
            "A activate ${alias} ability printed 2;\nA activate ${alias} ability printed 2;"
        );
        let (_, output) = run(&compiler, &actions(source, &two), true);
        facts(
            &output,
            &[
                &format!("${alias}.power = 2;"),
                &format!("${alias}.toughness = 1;"),
            ],
        );
        let pending = format!(
            "A activate ${alias} ability printed 2 hold;\nA activate ${alias} ability printed 2 hold;\nA activate ${alias} ability printed 2 hold;"
        );
        let (result, output) = run(&compiler, &actions(source, &pending), false);
        assert_eq!(
            result
                .fixture
                .engine
                .project(vizier_core::PlayerId(1))
                .stack
                .len(),
            2
        );
        assert!(output.is_empty());
        let live = crate::observe::live_aliases(&result.fixture.engine, &result.lineages);
        assert_eq!(
            result
                .fixture
                .engine
                .current_characteristics(live[*alias])
                .unwrap()
                .power
                .unwrap()
                .get(),
            0
        );
        let reset = reset
            .replace("card @pumper as", &format!("card \"{name}\" as"))
            .replace("$pumper ability printed 1", "$pumper ability printed 2")
            .replace("$other ability printed 1", "$other ability printed 2");
        let (_, output) = run(&compiler, &reset, true);
        facts(
            &output,
            &[
                "$pumper.power = 2;",
                "$pumper.toughness = 1;",
                "$other.power = 1;",
                "$other.toughness = 1;",
            ],
        );
    }
}

pub(crate) fn shroud_rejects_both_players_targets_and_repeated_grants_expire() {
    let compiler = compiler();
    for (alias, source) in [
        (
            "angel",
            include_str!("testdata/glimmering-angel-activation-review.mtg"),
        ),
        (
            "hoverguard",
            include_str!("testdata/advanced-hoverguard-activation-review.mtg"),
        ),
    ] {
        for actor in ["A", "B"] {
            let attempt = format!(
                "A activate ${alias} ability printed 2;\n{actor} cast @removal as $removal targeting ${alias};"
            );
            let attempt = if actor == "B" {
                attempt.replace("B cast", "A pass priority;\nB cast")
            } else {
                attempt
            };
            run(&compiler, &actions(source, &attempt), false);
        }
        let repeated = source.replace("blue: 1", "blue: 2").replace(
            &format!("  A activate ${alias} ability printed 2;"),
            &format!(
                "  A activate ${alias} ability printed 2;\n  A activate ${alias} ability printed 2;"
            ),
        );
        let (_, output) = run(&compiler, &repeated, true);
        facts(
            &output,
            &[
                &format!("${alias}.zone = A.graveyard;"),
                "$early_removal.zone = B.graveyard;",
            ],
        );
    }
}

pub(crate) fn death_tracking_includes_later_kills_but_expires_and_payment_may_be_declined() {
    let compiler = compiler();
    let vein = include_str!("testdata/vein-drinker-activation-review.mtg")
        .replace("toughness = 4;", "toughness = 6;")
        .replace("definitions {", "definitions {\n  card @removal { name = \"Generic Later Removal\"; types = [instant]; abilities { spell destroy_target card_type creature; } }");
    let same_turn = actions(
        &vein,
        "A activate $drinker ability printed 2 targeting $victim;\nA cast @removal as $removal targeting $victim;",
    );
    let (_, output) = run(&compiler, &same_turn, true);
    facts(
        &output,
        &[
            "$drinker.power = 5;",
            "$drinker.toughness = 5;",
            "$drinker.damage = 2;",
        ],
    );
    let next_turn = same_turn.replace("state {", "state {\n  turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }\n  priority { holder = A; started_with = A; passed = []; }\n  card \"Mountain\" as $draw { owner = B; zone = B.library; }");
    let next_turn = next_turn.replace(
        "A cast @removal",
        "A pass priority;\nB pass priority;\nB cast @removal",
    );
    let (_, output) = run(&compiler, &next_turn, true);
    facts(
        &output,
        &[
            "$drinker.power = 4;",
            "$drinker.toughness = 4;",
            "$drinker.damage = 0;",
            "$victim.zone = B.graveyard;",
        ],
    );
    // The countered spell leaves an empty stack. A pass would end the step and
    // the declared mana of the second activation.
    let declined = CASES[0].2.replace(
        "B payment auto;\n  B pass priority;\n  A pass priority;",
        "B payment cancel;",
    );
    assert_ne!(declined, CASES[0].2);
    let (_, output) = run(&compiler, &declined, true);
    facts(
        &output,
        &[
            "$draw.zone = B.library;",
            "$paid_replica.zone = A.graveyard;",
            "$replica.zone = A.graveyard;",
        ],
    );
}
