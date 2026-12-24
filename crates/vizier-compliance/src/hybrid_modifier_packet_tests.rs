//! Recipient impact: the eight assigned cards compose existing hybrid payment,
//! temporary source/target modifiers, counter costs, regeneration, persist and
//! surveil shapes. Owners are the existing MTG activation, continuous-effect,
//! replacement and library-choice machinery; no representation changes.
//! Positive proof is the eight canonical set cases below. Counterexamples
//! exercise cleanup, insufficient/wrong-color payment and instance isolation.
//! Both paths check initial roots, issued payments/choices and resolution;
//! unified integration admission remains unverified by this local packet.

use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const CASES: [&str; 8] = [
    include_str!("testdata/resolute-rider-probe.mtg"),
    include_str!("testdata/trostani-three-whispers-probe.mtg"),
    include_str!("testdata/duergar-cave-guard-probe.mtg"),
    include_str!("testdata/restless-apparition-probe.mtg"),
    include_str!("testdata/stillmoon-cavalier-probe.mtg"),
    include_str!("testdata/odious-trow-probe.mtg"),
    include_str!("testdata/deity-of-scars-probe.mtg"),
    include_str!("testdata/mind-drill-assailant-probe.mtg"),
];

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Resolute Rider",
            "Trostani, Three Whispers",
            "Duergar Cave-Guard",
            "Restless Apparition",
            "Stillmoon Cavalier",
            "Odious Trow",
            "Deity of Scars",
            "Mind Drill Assailant",
            "Murder",
            "Zombify",
            "Dry Spell",
            "Volcanic Spray",
            "Rockcaster Platoon",
            "Giant Octopus",
            "Balduvian Bears",
            "Barbarian Horde",
            "Amphin Cutthroat",
            "Bonebreaker Giant",
            "Moon Sprite",
            "Dwarven Trader",
            "Opt",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    })
}

fn run(source: &str, path: ExecutionPath) -> ExecutedFixture {
    let parsed = parse_input(source, "hybrid-activation-review.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut fixture = build_fixture(&input, pack).unwrap();
    fixture
        .engine
        .set_execution_mode(vizier_magic::ExecutionMode::Checked);
    let executed = execute_fixture_with_path(fixture, &input, path)
        .unwrap_or_else(|error| panic!("{path:?}: {error}\n{source}"));
    assert_eq!(
        executed.report.category,
        CaseCategory::Legal,
        "{path:?}: {:?}\n{source}",
        executed.report
    );
    assert!(executed.report.replay_checked);
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    assert!(executed.report.outcomes.iter().all(|outcome| matches!(
        outcome.result(),
        proto::ActionResult::Committed | proto::ActionResult::Suspended
    )));
    executed
}

fn card_cases(cases: &[&str]) {
    for source in cases {
        let parsed = parse_input(source, "hybrid-activation-review.mtg").unwrap();
        let pack = compiler().compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let outputs = [ExecutionPath::Native, ExecutionPath::PlayerView].map(|path| {
            let executed = run(source, path);
            serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
        });
        assert_eq!(outputs[0], outputs[1]);
    }
}

pub(crate) fn source_activation_cases() {
    card_cases(&CASES[..4]);
}

pub(crate) fn target_and_choice_cases() {
    card_cases(&CASES[4..]);
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn rejected(source: &str) {
    let parsed = parse_input(source, "hybrid-payment-refusal.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        // Prove that both initial recipients can act before accepting an early
        // recipient legality refusal. Coverage/export/budget errors must fail.
        run(&actions(source, "A pass priority;"), path);
        let result =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path);
        if let Err(error) = &result
            && path == ExecutionPath::PlayerView
            && error.kind() == crate::ComplianceErrorKind::RecipientRejected
        {
            continue;
        }
        let executed = result.unwrap();
        assert_eq!(
            executed.report.category,
            CaseCategory::Illegal,
            "{path:?}: {:?}",
            executed.report
        );
        if path == ExecutionPath::Native {
            assert_eq!(
                executed.report.diagnostic.as_deref(),
                Some("cannot_pay"),
                "{:?}",
                executed.report
            );
        }
        assert_eq!(executed.report.outcomes.len(), input.actions.len());
        assert_eq!(
            executed.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        assert!(
            executed.report.outcomes[..input.actions.len() - 1]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    proto::ActionResult::Committed | proto::ActionResult::Suspended
                ))
        );
    }
}

pub(crate) fn hybrid_payment_and_counter_restrictions() {
    for (index, old_pool, wrong_pool, activation) in [
        (0, "", "blue: 5", "A activate $rider ability printed 1;"),
        (
            1,
            "green: 2, white: 4",
            "black: 6",
            "A activate $trostani ability printed 2 targeting $vigilant;",
        ),
        (
            2,
            "red: 1",
            "blue: 1",
            "A activate $guard ability printed 2;",
        ),
        (
            3,
            "",
            "blue: 6",
            "A activate $apparition ability printed 1;",
        ),
        (
            4,
            "black: 11, green: 1, red: 1",
            "red: 4",
            "A activate $cavalier ability printed 4;",
        ),
        (
            5,
            "green: 2, colorless: 1, black: 2",
            "green: 1",
            "A activate $trow ability printed 1;",
        ),
        (6, "", "blue: 2", "A activate $deity ability printed 3;"),
        (7, "", "blue: 2", "A activate $assailant ability printed 2;"),
    ] {
        let source = actions(CASES[index], activation);
        // An empty old pool marks a script that pays from declared lands.
        rejected(&if old_pool.is_empty() {
            let count = wrong_pool.strip_prefix("blue: ").unwrap();
            replace_lands(&source, &[("Island", count.parse().unwrap())])
        } else {
            replace_pool(&source, old_pool, wrong_pool)
        });
    }
    // A regeneration activation pays a real source counter; mana alone is not
    // sufficient. The canonical case proves both available counters can be paid.
    rejected(
        &actions(CASES[6], "A activate $deity ability printed 3;")
            .replace("counters = { \"-1/-1\": 2 };", ""),
    );
    for (index, old_pool, alternate) in [
        (1, "green: 2, white: 4", "green: 1, white: 5"),
        (2, "red: 1", "white: 1"),
        // Dry Spell still needs one black. After that cast, the Cavalier's
        // hybrid activations must use white.
        (
            4,
            "black: 11, green: 1, red: 1",
            "white: 10, black: 1, green: 1, red: 1",
        ),
        (
            5,
            "green: 2, colorless: 1, black: 2",
            "black: 4, colorless: 1",
        ),
    ] {
        card_cases(&[&replace_pool(CASES[index], old_pool, alternate)]);
    }
    // Retain the nonhybrid black cost of the printed destruction spell.
    card_cases(&[&replace_lands(CASES[0], &[("Swamp", 7), ("Island", 1)])]);
}

fn replace_pool(source: &str, old: &str, replacement: &str) -> String {
    let anchor = format!("mana A = {{ {old} }};");
    assert!(
        source.contains(&anchor),
        "hybrid payment pool anchor: {old}"
    );
    source.replacen(&anchor, &format!("mana A = {{ {replacement} }};"), 1)
}

/// Replace every land that player A declares with the given lands.
fn replace_lands(source: &str, lands: &[(&str, usize)]) -> String {
    let declared = |line: &&str| line.contains(" as $a_") && line.contains("zone = battlefield; }");
    assert!(source.lines().any(|line| declared(&line)), "declared lands");
    let cards = lands
        .iter()
        .flat_map(|(name, count)| {
            (1..=*count).map(move |index| {
                format!(
                    "  card \"{name}\" as $a_{}_{index} {{ owner = A; controller = A; zone = battlefield; }}\n",
                    name.to_lowercase()
                )
            })
        })
        .collect::<String>();
    let kept = source
        .lines()
        .filter(|line| !declared(line))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(kept.contains("state {"));
    kept.replacen("state {", &format!("state {{\n{cards}"), 1)
}

fn keyword(executed: &ExecutedFixture, alias: &str, name: &str) -> bool {
    let engine = &executed.fixture.engine;
    let id = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for(name)
        .unwrap();
    let object = crate::observe::live_aliases(engine, &executed.lineages)[alias];
    engine
        .current_characteristics(object)
        .unwrap()
        .keywords
        .contains(&id)
}

pub(crate) fn temporary_modifiers_expire_and_stay_on_their_recipient() {
    for (card, pool, actions, alias, keywords, stats) in [
        (
            "Resolute Rider",
            "white: 5",
            "A activate $subject ability printed 1; A activate $subject ability printed 2;",
            "subject",
            &["Lifelink", "Indestructible"][..],
            (4, 2, 4, 2),
        ),
        (
            "Duergar Cave-Guard",
            "red: 2",
            "A activate $subject ability printed 2; A activate $subject ability printed 2;",
            "subject",
            &[][..],
            (3, 3, 1, 3),
        ),
        (
            "Restless Apparition",
            "black: 6",
            "A activate $subject ability printed 1; A activate $subject ability printed 1;",
            "subject",
            &[][..],
            (8, 8, 2, 2),
        ),
        (
            "Stillmoon Cavalier",
            "black: 6",
            "A activate $subject ability printed 2; A activate $subject ability printed 3; \
          A activate $subject ability printed 4; A activate $subject ability printed 4;",
            "subject",
            &["Flying", "First strike"][..],
            (4, 1, 2, 1),
        ),
        (
            "Trostani, Three Whispers",
            "green: 2, white: 4",
            "A activate $subject ability printed 1 targeting $target; \
          A activate $subject ability printed 2 targeting $target; \
          A activate $subject ability printed 3 targeting $target;",
            "target",
            &["Deathtouch", "Vigilance", "Double strike"][..],
            (1, 1, 1, 1),
        ),
    ] {
        let source = format!(
            r#"
compliance = 3;
id = "foundation.review.hybrid_temporary_modifiers";
case = "Paid modifiers stack, affect only their recipients, and expire";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["foundation", "activated-ability", "duration"];
covers = ["602.2b", "611.2a", "514.2"];
definitions {{
  card @target {{ name = "Generic Keyword Recipient"; types = [creature]; power = 1; toughness = 1; }}
}}
state {{
  turn {{ number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }}
  priority {{ holder = A; started_with = A; passed = []; }}
  mana A = {{ {pool} }};
  card "{card}" as $subject {{ owner = A; controller = A; zone = battlefield; }}
  card "{card}" as $other_subject {{ owner = B; controller = B; zone = battlefield; }}
  card @target as $target {{ owner = B; controller = B; zone = battlefield; }}
  card @target as $other_target {{ owner = B; controller = B; zone = battlefield; }}
}}
actions {{ {actions} }}
"#
        );
        let expiring = source.trim_end().strip_suffix('}').unwrap().to_owned()
            + "checkpoint; A pass priority; B pass priority; }";
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let before = run(&source, path);
            let after = run(&expiring, path);
            for name in keywords {
                assert!(keyword(&before, alias, name), "{card}: {name}");
                assert!(!keyword(&after, alias, name), "{card}: {name}");
                assert!(!keyword(&before, &format!("other_{alias}"), name));
            }
            let characteristics = |executed: &ExecutedFixture, name: &str| {
                let engine = &executed.fixture.engine;
                let object = crate::observe::live_aliases(engine, &executed.lineages)[name];
                let current = engine.current_characteristics(object).unwrap();
                (
                    current.power.unwrap().get(),
                    current.toughness.unwrap().get(),
                )
            };
            assert_eq!(
                characteristics(&before, alias),
                (stats.0, stats.1),
                "{card}"
            );
            assert_eq!(characteristics(&after, alias), (stats.2, stats.3), "{card}");
            assert_eq!(
                characteristics(&before, &format!("other_{alias}")),
                (stats.2, stats.3),
                "{card}"
            );
        }
    }
}
