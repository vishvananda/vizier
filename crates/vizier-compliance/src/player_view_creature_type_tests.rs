//! The same positive and negative Oracle cases exercise both command paths.
use crate::ExecutionPath;

pub(crate) fn chosen_creature_type_positive_foundations_agree_through_player_view() {
    compare(&[
        ("foundation/05-effects/chosen-creature-type-other-type", 0),
        (
            "foundation/05-effects/chosen-creature-type-black-blocker",
            0,
        ),
        (
            "foundation/05-effects/chosen-creature-type-artifact-blocker",
            0,
        ),
    ]);
}

pub(crate) fn chosen_creature_type_near_misses_agree_through_player_view() {
    compare(&[
        ("foundation/05-effects/chosen-creature-type-fear", 1),
        ("foundation/05-effects/chosen-creature-type-no-choice", 0),
        (
            "foundation/05-effects/chosen-creature-type-source-leaves",
            0,
        ),
    ]);
}

pub(crate) fn cover_of_darkness_agrees_through_player_view() {
    compare(&[("sets/ONS/cover-of-darkness", 0)]);
}

#[test]
fn chosen_type_keeps_noncreature_traits_and_restores_all_original_subtypes() {
    macro_rules! fixture {
        ($variant:literal) => {
            (
                $variant,
                include_bytes!(concat!(
                    "testdata/chosen-creature-type-",
                    $variant,
                    "-generic.mtg"
                ))
                .as_slice(),
                include_str!(concat!(
                    "testdata/chosen-creature-type-",
                    $variant,
                    "-generic.check"
                )),
            )
        };
    }
    let fixtures = [
        fixture!("colored-cost"),
        fixture!("expiry"),
        fixture!("replacement"),
    ];
    let sources = fixtures.map(|(_, source, _)| source);
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (name, source, check) in fixtures {
        let native = run(source, name, ExecutionPath::Native);
        let recipient = run(source, name, ExecutionPath::PlayerView);
        let observation = String::from_utf8_lossy(&native.output);
        assert_eq!(native.code, 0, "{name}: {observation}");
        assert_eq!(recipient.code, native.code, "{name}");
        assert_eq!(recipient.output, native.output, "{name}");
        for expected in check.lines() {
            assert!(
                observation.lines().any(|line| line == expected),
                "{name}: {observation}"
            );
        }
    }
}

fn compare(cases: &[(&str, u8)]) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let fixtures = cases
        .iter()
        .map(|(name, expected)| {
            let relative = format!("compliance/cases/{name}.mtg");
            let source = std::fs::read(root.join(&relative)).unwrap();
            (relative, source, *expected)
        })
        .collect::<Vec<_>>();
    let sources = fixtures
        .iter()
        .map(|(_, source, _)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (name, source, expected) in fixtures {
        let native = run(&source, &name, ExecutionPath::Native);
        let recipient = run(&source, &name, ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            expected,
            "native {name}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            expected,
            "recipient {name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        if expected == 0 {
            assert_eq!(recipient.output, native.output, "observations {name}");
        }
    }
}

#[test]
fn concurrent_creature_type_choices_follow_each_source_incarnation() {
    let source = include_str!(
        "../../../compliance/cases/foundation/05-effects/chosen-creature-type-source-leaves.mtg"
    );
    let prefix = source.split_once("actions {").unwrap().0.replace(
        "  mana A = { white: 1, colorless: 1, black: 1 };",
        concat!(
            "  mana A = { white: 2, blue: 1, colorless: 4, black: 3 };\n",
            "  card \"Cover of Darkness\" as $second { owner = A; controller = A; zone = hand; }\n",
            "  card \"Glory Seeker\" as $human { counters = {\"+0/+1\": 1}; owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }"
        ),
    );
    let mut setup = String::from(
        "A cast $subject; A choose for $subject choice 0 = Elf; A cast $second; A choose for $second choice 0 = Human;",
    );
    let mut fixtures = Vec::new();
    for (step, continuation, elf_fear, human_fear) in [
        (0, "", true, true),
        (
            1,
            "A cast \"Disperse\" as $bounce targeting $subject;",
            false,
            true,
        ),
        (
            2,
            "A cast $subject; A choose for $subject choice 0 = Human;",
            false,
            true,
        ),
        (
            3,
            "A cast \"Demystify\" as $destroy_second targeting $second;",
            false,
            true,
        ),
        (
            4,
            "A cast \"Demystify\" as $destroy_first targeting $subject;",
            false,
            false,
        ),
    ] {
        setup.push_str(continuation);
        for (attacker, fear) in [("attacker", elf_fear), ("human", human_fear)] {
            let body = format!(
                "{prefix}actions {{ {setup} A attack [${attacker}] at B hold; B block [$blocker -> ${attacker}]; }}"
            );
            fixtures.push((
                format!("type-incarnation-{step}-{attacker}.mtg"),
                body,
                u8::from(fear),
            ));
        }
    }
    let sources = fixtures
        .iter()
        .map(|(_, body, _)| body.as_bytes())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (name, body, expected) in fixtures {
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = run(body.as_bytes(), &name, path);
            assert_eq!(
                result.code,
                expected,
                "{path:?} {name}: {}",
                String::from_utf8_lossy(&result.output)
            );
            if expected == 1 {
                let parsed = crate::parse_input(&body, &name).unwrap();
                let pack = crate::compile_fixture_pack(&parsed).unwrap();
                let input = crate::elaborate_input(parsed, &pack).unwrap();
                let result = crate::execute_fixture_with_path(
                    crate::build_fixture(&input, pack).unwrap(),
                    &input,
                    path,
                )
                .unwrap();
                assert_eq!(
                    result.report.outcomes.len(),
                    input.actions.len(),
                    "only the final block may reject"
                );
                assert!(result.report.outcomes[..input.actions.len() - 1].iter().all(|outcome| matches!(outcome.result(), vizier_protocol::vizier::test::compliance::v1::ActionResult::Committed | vizier_protocol::vizier::test::compliance::v1::ActionResult::Suspended)));
            }
        }
    }
}
