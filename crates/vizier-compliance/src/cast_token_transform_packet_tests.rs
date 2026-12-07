//! Recipient impact: the packet composes existing spell selectors, defined-token
//! creation, sacrifice costs, recruit, creature-count characteristics, transform,
//! upkeep history and combat restrictions. No production representation changes.
//! Owners: `compiler_triggers::spell_cast_token`, `upkeep_transform`, the shared
//! token/draw actions, and Magic's combat and characteristic evaluators.
//! Positive proof is the eight canonical set cases. Negative proof below covers
//! cast filters, payment eligibility, per-player history and blocking capacity;
//! registered recruit and required-block foundations supply the paired rule cases.
//! Local comparisons wire-round-trip both recipients at affected action boundaries.
//! Unified integration recipient admission remains unverified by this packet.
use crate::{CaseCategory, CasePackCompiler, ExecutedFixture, ExecutionPath};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const EFFICIENT: &str = include_str!("testdata/efficient-construction-probe.mtg");
const SIGIL: &str = include_str!("testdata/sigil-of-the-empty-throne-probe.mtg");
const HERMIT: &str =
    include_str!("../../../compliance/cases/sets/DKA/hinterland-hermit-hinterland-scourge.mtg");
const TANGLE: &str =
    include_str!("../../../compliance/cases/sets/EMN/tangleclaw-werewolf-fibrous-entangler.mtg");
const GARRISON: &str = include_str!("../../../compliance/cases/sets/HOB/esgaroth-garrison.mtg");
const SAI: &str = include_str!("../../../compliance/cases/sets/M19/sai-master-thopterist.mtg");
const SAI_CAST_FILTER: &str = include_str!("testdata/sai-cast-filter-legacy-review.mtg");
const SPIDER: &str = include_str!("../../../compliance/cases/sets/PC2/dragonlair-spider.mtg");
const FIEND: &str = include_str!("testdata/goblin-fire-fiend-probe.mtg");

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Efficient Construction",
            "Sigil of the Empty Throne",
            "Goblin Firebomb",
            "Mists of Littjara",
            "Armored Cancrix",
            "Dark Ritual",
            "Hinterland Hermit // Hinterland Scourge",
            "Tangleclaw Werewolf // Fibrous Entangler",
            "Kraken Hatchling",
            "Esgaroth Garrison",
            "Murder",
            "Sai, Master Thopterist",
            "Reach Through Mists",
            "Crimson Kobolds",
            "Urza's Bauble",
            "Opt",
            "Memnite",
            "Dragonlair Spider",
            "Silent Observer",
            "Mending Touch",
            "Goblin Fire Fiend",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    })
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn run(source: &str, path: ExecutionPath, legal: bool) -> (ExecutedFixture, String) {
    let parsed = crate::parse_input(source, "cast-token-transform-review.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let result = match crate::execute_fixture_with_path(
        crate::build_fixture(&input, pack.clone()).unwrap(),
        &input,
        path,
    ) {
        Ok(result) => result,
        Err(error) if !legal && matches!(path, ExecutionPath::PlayerView) => {
            assert_eq!(
                error.kind(),
                crate::ComplianceErrorKind::RecipientRejected,
                "{source}: {error:?}"
            );
            // The binder can reject the final illegal intent before engine submission.
            // Replaying every earlier action excludes an unrelated coverage failure.
            let mut prefix = input.clone();
            prefix.actions.pop().unwrap();
            if prefix.actions.is_empty() {
                // These fixtures start with A's priority. A legal pass exercises
                // both initial recipient views when there is no earlier intent.
                return run(&actions(source, "A pass priority;"), path, true);
            }
            let result = crate::execute_fixture_with_path(
                crate::build_fixture(&prefix, pack).unwrap(),
                &prefix,
                path,
            )
            .unwrap();
            assert_eq!(result.report.category, CaseCategory::Legal);
            assert_eq!(result.report.outcomes.len(), prefix.actions.len());
            assert!(result.report.replay_checked);
            assert!(result.report.outcomes.iter().all(|outcome| matches!(
                outcome.result(),
                ActionResult::Committed | ActionResult::Suspended
            )));
            let output =
                crate::serialize_observation(&crate::observe(&result, &prefix).unwrap()).unwrap();
            return (result, output);
        }
        Err(error) => panic!("{source}\n{error:?}"),
    };
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{source}\n{:?}",
        result.report
    );
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    let preceding = input.actions.len() - usize::from(!legal);
    assert!(
        result.report.outcomes[..preceding]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                ActionResult::Committed | ActionResult::Suspended
            )),
        "{:?}",
        result.report
    );
    if legal {
        assert!(result.report.replay_checked);
    } else {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            ActionResult::Rejected
        );
        assert!(
            !matches!(
                result.report.diagnostic.as_deref(),
                Some("no_priority" | "priority_unavailable" | "decision_pending")
            ),
            "{:?}",
            result.report
        );
    }
    let output = crate::serialize_observation(&crate::observe(&result, &input).unwrap()).unwrap();
    if !legal && matches!(path, ExecutionPath::Native) {
        run(source, ExecutionPath::PlayerView, false);
    }
    (result, output)
}

fn facts(output: &str, expected: &str) {
    for fact in expected.lines().filter(|line| !line.is_empty()) {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
}

fn tokens(output: &str) -> usize {
    output
        .lines()
        .filter(|line| {
            line.starts_with("$created_token_") && line.ends_with(".zone = battlefield;")
        })
        .count()
}

fn paired_cases(cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        let (_, native) = run(source, ExecutionPath::Native, true);
        let (_, recipient) = run(source, ExecutionPath::PlayerView, true);
        assert_eq!(native, recipient);
        let expected = vizier_compliance_core::template::expand_check(expected, source, None)
            .expect("bound case checks");
        facts(&native, &expected);
    }
}

pub(crate) fn cast_token_cases_agree_through_player_view() {
    paired_cases(&[
        (
            EFFICIENT,
            include_str!("testdata/efficient-construction-probe.check"),
        ),
        (
            SIGIL,
            include_str!("testdata/sigil-of-the-empty-throne-probe.check"),
        ),
        (
            SAI,
            include_str!("testdata/sai-master-thopterist-probe.check"),
        ),
        (
            SPIDER,
            include_str!("../../../compliance/cases/sets/PC2/dragonlair-spider.check"),
        ),
    ]);
}

pub(crate) fn creature_cases_agree_through_player_view() {
    paired_cases(&[
        (
            HERMIT,
            include_str!(
                "../../../compliance/cases/sets/DKA/hinterland-hermit-hinterland-scourge.check"
            ),
        ),
        (
            TANGLE,
            include_str!(
                "../../../compliance/cases/sets/EMN/tangleclaw-werewolf-fibrous-entangler.check"
            ),
        ),
        (
            GARRISON,
            include_str!("testdata/esgaroth-garrison-probe.check"),
        ),
        (
            FIEND,
            include_str!("testdata/goblin-fire-fiend-probe.check"),
        ),
    ]);
}

pub(crate) fn spell_filters_counts_and_trigger_resolution_are_exact() {
    for (source, card, target) in [
        (EFFICIENT, "Goblin Firebomb", ""),
        (SIGIL, "Mists of Littjara", " targeting $host"),
    ] {
        for body in [
            "A cast \"Dark Ritual\" as $miss;".to_owned(),
            format!("A pass priority; B cast \"{card}\" as $foreign{target};"),
        ] {
            let (_, output) = run(&actions(source, &body), ExecutionPath::Native, true);
            assert_eq!(tokens(&output), 0, "{output}");
        }
        let body =
            format!("A cast \"{card}\" as $spell{target} hold; A pass priority; B pass priority;");
        let boundary = actions(source, &body);
        let (_, output) = run(&boundary, ExecutionPath::Native, true);
        let (_, recipient) = run(&boundary, ExecutionPath::PlayerView, true);
        assert_eq!(output, recipient);
        facts(
            &output,
            "$spell.zone = stack;\n$created_token_1.zone = battlefield;",
        );
        assert_eq!(tokens(&output), 1);
        let body = format!("A cast \"{card}\" as $one{target}; A cast \"{card}\" as $two{target};");
        let (_, output) = run(&actions(source, &body), ExecutionPath::Native, true);
        assert_eq!(tokens(&output), 2);
    }
    for (source, kind) in [(SAI_CAST_FILTER, "artifact")] {
        let source = source.replace(
            "definitions {",
            "definitions { card @miss { name = \"Generic Cast Near Miss\"; types = [instant]; }",
        );
        for body in [
            "A cast @miss as $miss;".to_owned(),
            // The opponent can cast the generic permanent only when it has flash.
            format!("A pass priority; B cast @{kind} as $foreign;"),
        ] {
            let source = source.replace(
                "types = [artifact]; }",
                "types = [artifact]; abilities { keyword flash; } }",
            );
            let (_, output) = run(&actions(&source, &body), ExecutionPath::Native, true);
            assert_eq!(tokens(&output), 0, "{output}");
        }
        let body = format!("A cast @{kind} as $spell hold; A pass priority; B pass priority;");
        let boundary = actions(&source, &body);
        let (_, output) = run(&boundary, ExecutionPath::Native, true);
        let (_, recipient) = run(&boundary, ExecutionPath::PlayerView, true);
        assert_eq!(output, recipient);
        facts(
            &output,
            "$spell.zone = stack;\n$created_token_1.zone = battlefield;",
        );
        assert_eq!(tokens(&output), 1);
        let (_, output) = run(
            &actions(
                &source,
                &format!("A cast @{kind} as $one; A cast @{kind} as $two;"),
            ),
            ExecutionPath::Native,
            true,
        );
        assert_eq!(tokens(&output), 2);
    }
    let (_, output) = run(
        &actions(
            SPIDER,
            "A pass priority; B cast \"Mending Touch\" as $own targeting $subject;",
        ),
        ExecutionPath::Native,
        true,
    );
    assert_eq!(tokens(&output), 0);
}

#[test]
fn sai_requires_two_distinct_controlled_artifacts_and_exact_mana() {
    const PAYMENT: &str =
        include_str!("../../../compliance/cases/sets/M19/sai-master-thopterist.mtg");
    let activate = "A activate $sai ability printed 2 choosing { sacrifice = $first_fodder; sacrifice = $second_fodder; };";
    let mana = "blue: 1, colorless: 2, red: 2";
    let owned = "as $second_fodder { owner = A; controller = A;";
    assert!(PAYMENT.contains(mana));
    assert!(PAYMENT.contains(owned));
    for source in [
        PAYMENT.replace(mana, "blue: 1"),
        PAYMENT.replace(mana, "colorless: 2"),
        PAYMENT.replace(owned, "as $second_fodder { owner = B; controller = B;"),
        PAYMENT.replace(
            "card \"Urza's Bauble\" as $second_fodder",
            "card \"Crimson Kobolds\" as $second_fodder",
        ),
    ] {
        let (_, output) = run(&actions(&source, activate), ExecutionPath::Native, false);
        facts(
            &output,
            "$first_fodder.zone = battlefield;\n$second_fodder.zone = battlefield;\n$drawn.zone = A.library;",
        );
    }
    for bad in [
        "A activate $sai ability printed 2 choosing { sacrifice = $first_fodder; };",
        "A activate $sai ability printed 2 choosing { sacrifice = $first_fodder; sacrifice = $first_fodder; };",
    ] {
        let (_, output) = run(&actions(PAYMENT, bad), ExecutionPath::Native, false);
        facts(
            &output,
            "$first_fodder.zone = battlefield;\n$second_fodder.zone = battlefield;\n$drawn.zone = A.library;",
        );
    }
    // Costs are paid at announcement, and drawing waits for resolution.
    let (_, output) = run(
        &actions(PAYMENT, &activate.replace(" choosing", " hold choosing")),
        ExecutionPath::Native,
        true,
    );
    facts(
        &output,
        "$first_fodder.zone = A.graveyard;\n$second_fodder.zone = A.graveyard;\n$drawn.zone = A.library;",
    );
    // Artifact creatures are legal, and neither tapping nor summoning sickness matters.
    let mut source = PAYMENT.to_owned();
    for alias in ["first_fodder", "second_fodder"] {
        let artifact = format!(
            "card \"Urza's Bauble\" as ${alias} {{ owner = A; controller = A; zone = battlefield; }}"
        );
        let creature = format!(
            "card \"Memnite\" as ${alias} {{ owner = A; controller = A; zone = battlefield; tapped = true; controlled_since = 1; }}"
        );
        assert!(source.contains(&artifact));
        source = source.replace(&artifact, &creature);
    }
    let (_, output) = run(&actions(&source, activate), ExecutionPath::Native, true);
    facts(&output, "$drawn.zone = A.hand;");
}

pub(crate) fn hermit_uses_each_players_previous_turn_count_on_each_face() {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/07-turn"
    ));
    for suffix in [
        "zero",
        "one",
        "two",
        "three",
        "opponent-two",
        "split-one-each",
        "back-zero",
        "back-one",
    ] {
        let source = std::fs::read_to_string(root.join(format!("upkeep-transform-{suffix}.mtg")))
            .unwrap()
            .replace(
                "Generic Quiet Human // Generic Busy Wolf",
                "Hinterland Hermit // Hinterland Scourge",
            );
        let check =
            std::fs::read_to_string(root.join(format!("upkeep-transform-{suffix}.check"))).unwrap();
        let check = vizier_compliance_core::template::expand_check(&check, &source, None)
            .expect("bound transform checks")
            .replace("Generic Quiet Human", "Hinterland Hermit")
            .replace("Generic Busy Wolf", "Hinterland Scourge");
        let (_, output) = run(&source, ExecutionPath::Native, true);
        facts(&output, &check);
    }
}

fn combat_source(name: &str, face: &str, body: &str, blocking: bool) -> String {
    let (controller, opponent) = if blocking { ("B", "A") } else { ("A", "B") };
    format!(
        r#"
compliance = 3;
id = "test.cast_token_transform_combat";
case = "Assigned Oracle combat restriction";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {{
  card @other {{ name = "Generic Combat Witness"; types = [creature]; power = 1; toughness = 9; }}
}}
state {{
  card "{name}" as $subject {{ owner = {controller}; controller = {controller}; zone = battlefield; {face} controlled_since = before_current_turn; }}
  card @other as $first {{ owner = {opponent}; controller = {opponent}; zone = battlefield; controlled_since = before_current_turn; }}
  card @other as $second {{ owner = {opponent}; controller = {opponent}; zone = battlefield; controlled_since = before_current_turn; }}
  card @other as $third {{ owner = {opponent}; controller = {opponent}; zone = battlefield; controlled_since = before_current_turn; }}
}}
actions {{ {body} }}
"#
    )
}

pub(crate) fn required_blockers_and_both_faces_block_capacity_are_enforced() {
    for (name, face) in [
        ("Goblin Fire Fiend", ""),
        ("Hinterland Hermit // Hinterland Scourge", "face = back;"),
        ("Tangleclaw Werewolf // Fibrous Entangler", "face = back;"),
    ] {
        for (block, legal) in [("[]", false), ("[$first -> $subject]", true)] {
            let source = combat_source(
                name,
                face,
                &format!("A attack [$subject] at B hold; B block {block};"),
                false,
            );
            run(&source, ExecutionPath::Native, legal);
        }
        let source = combat_source(
            name,
            face,
            "A attack [$subject] at B hold; B block [];",
            false,
        )
        .replace(
            "zone = battlefield; controlled_since",
            "zone = battlefield; tapped = true; controlled_since",
        );
        run(&source, ExecutionPath::Native, true);
    }
    for name in [
        "Hinterland Hermit // Hinterland Scourge",
        "Tangleclaw Werewolf // Fibrous Entangler",
    ] {
        run(
            &combat_source(
                name,
                "face = front;",
                "A attack [$subject] at B hold; B block [];",
                false,
            ),
            ExecutionPath::Native,
            true,
        );
    }
    for (face, power) in [("front", 2), ("back", 4)] {
        for (attackers, blocks, legal) in [
            (
                "$first, $second",
                "$subject -> $first, $subject -> $second",
                true,
            ),
            (
                "$first, $second, $third",
                "$subject -> $first, $subject -> $second, $subject -> $third",
                false,
            ),
        ] {
            let body = format!(
                "A attack [{attackers}] at B hold; B block [{blocks}]; {}",
                if legal {
                    format!("B assign combat_damage from $subject = [$first: {power}, $second: 0];")
                } else {
                    String::new()
                }
            );
            let source = combat_source(
                "Tangleclaw Werewolf // Fibrous Entangler",
                &format!("face = {face};"),
                &body,
                true,
            );
            let (_, output) = run(&source, ExecutionPath::Native, legal);
            if legal {
                facts(&output, "$subject.damage = 2;");
            }
        }
    }
}

pub(crate) fn recruit_counts_current_creatures_and_pump_expires_at_cleanup() {
    let source = GARRISON.replace("white: 2, colorless: 8", "white: 2, colorless: 8, black: 2");
    let (_, output) = run(
        &actions(
            &source,
            r#"A cast $garrison; A choose for $garrison choice 0 = $drawn; A cast "Murder" as $remove targeting $other;"#,
        ),
        ExecutionPath::Native,
        true,
    );
    facts(&output, "$garrison.power = 2;\n$other.zone = A.graveyard;");
    let (_, output) = run(
        &actions(
            &source.replace(
                "card \"Urza's Bauble\" as $drawn;",
                "card \"Plains\" as $drawn;",
            ),
            "A cast $garrison; A choose for $garrison choice 0 = $drawn;",
        ),
        ExecutionPath::Native,
        true,
    );
    facts(&output, "$garrison.power = 2;\n$drawn.zone = A.graveyard;");
    assert_eq!(tokens(&output), 0);
    let source = FIEND.replace("state {", "state { turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; } priority { holder = A; started_with = A; passed = []; }").replace("owner = A; zone = hand;", "owner = A; controller = A; zone = battlefield;");
    let (_, output) = run(
        &actions(
            &source,
            "A activate $subject ability printed 3; A activate $subject ability printed 3; A pass priority; B pass priority;",
        ),
        ExecutionPath::Native,
        true,
    );
    facts(
        &output,
        "$subject.power = 1;\n$subject.toughness = 1;\nturn.active_player = B;",
    );
}

pub(crate) fn transform_and_pump_enforce_printed_colored_costs() {
    for source in [
        TANGLE.replace("green: 1, colorless: 6", "green: 1, colorless: 5"),
        TANGLE.replace("green: 1, colorless: 6", "colorless: 7"),
    ] {
        let (_, output) = run(
            &actions(&source, "A activate $subject ability printed 2;"),
            ExecutionPath::Native,
            false,
        );
        facts(
            &output,
            "$subject.name = \"Tangleclaw Werewolf\";\n$subject.power = 2;\n$subject.toughness = 4;",
        );
    }
    let source = FIEND
        .replace("red: 3, colorless: 3", "colorless: 1")
        .replace(
            "owner = A; zone = hand;",
            "owner = A; controller = A; zone = battlefield;",
        );
    let (_, output) = run(
        &actions(&source, "A activate $subject ability printed 3;"),
        ExecutionPath::Native,
        false,
    );
    facts(&output, "$subject.power = 1;\n$subject.toughness = 1;");
}

pub(crate) fn generic_token_and_sacrifice_foundations_have_focused_proof() {
    for (source, check) in [
        (
            include_str!("testdata/cast-artifact-defined-token-probe.mtg"),
            include_str!("testdata/cast-artifact-defined-token-probe.check"),
        ),
        (
            include_str!("testdata/cast-enchantment-defined-token-probe.mtg"),
            include_str!("testdata/cast-enchantment-defined-token-probe.check"),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/opponent-cast-defined-token.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/opponent-cast-defined-token.check"
            ),
        ),
        (
            include_str!("testdata/two-artifact-sacrifice-draw-probe.mtg"),
            include_str!("testdata/two-artifact-sacrifice-draw-probe.check"),
        ),
    ] {
        let (_, output) = run(source, ExecutionPath::Native, true);
        let (_, recipient) = run(source, ExecutionPath::PlayerView, true);
        assert_eq!(output, recipient);
        facts(&output, check);
    }
    run(
        include_str!("testdata/two-artifact-sacrifice-draw-rejects-one-probe.mtg"),
        ExecutionPath::Native,
        false,
    );
}
