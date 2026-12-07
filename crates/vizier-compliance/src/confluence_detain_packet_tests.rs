//! These cards compose existing modal, keyword, captured-set and detain shapes.
//! Owners: `compiler_modal`, `compiler_detain`, `captured_rule::Detain`, `game::detain`,
//! and the existing scavenge/proliferate and continuous-effect evaluators.
//! Every counterexample uses both native and issued `PlayerView` execution, including
//! recipient boundaries at each action. Publication admission remains unverified
//! without the integration checkout report; this packet adds no representation.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const CONFLUENCE: &str =
    include_str!("../../../compliance/cases/sets/C15/righteous-confluence.mtg");
const BRIDGE: &str = include_str!("testdata/crashing-drawbridge-probe.mtg");
const BLOOM: &str = include_str!("../../../compliance/cases/sets/ONE/cankerbloom.mtg");
const SCORPION: &str = include_str!("../../../compliance/cases/sets/RTR/sluiceway-scorpion.mtg");
const JUSTICIAR: &str = include_str!("../../../compliance/cases/sets/RTR/azorius-justiciar.mtg");
const SKYWATCH: &str = include_str!("../../../compliance/cases/sets/RTR/isperia-s-skywatch.mtg");
const SKYKNIGHT: &str = include_str!("testdata/lyev-skyknight-probe.mtg");
const SPIRIT: &str = include_str!("../../../compliance/cases/sets/RTR/soulsworn-spirit.mtg");

fn actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{ {actions} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn run(source: &str, legal: bool) -> ExecutedFixture {
    run_paths(
        source,
        legal,
        &[ExecutionPath::Native, ExecutionPath::PlayerView],
    )
}

fn run_paths(source: &str, legal: bool, paths: &[ExecutionPath]) -> ExecutedFixture {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Righteous Confluence",
            "Seal of Cleansing",
            "Crashing Drawbridge",
            "Memnite",
            "Cankerbloom",
            "Sluiceway Scorpion",
            "Azorius Justiciar",
            "Phyrexian Snowcrusher",
            "Snow-Covered Swamp",
            "Frog Tongue",
            "Marble Chalice",
            "Darksteel Citadel",
            "Isperia's Skywatch",
            "Lyev Skyknight",
            "Soulsworn Spirit",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "confluence-detain-review.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut last = None;
    for &path in paths {
        let result = match execute_fixture_with_path(
            build_fixture(&input, pack.clone()).unwrap(),
            &input,
            path,
        ) {
            Ok(result) => result,
            Err(error)
                if !legal
                    && path == ExecutionPath::PlayerView
                    && error.kind() == crate::ComplianceErrorKind::RecipientRejected =>
            {
                // A recipient can refuse the final action before issuing a handle.
                // Re-run its prefix to prove it did not reject an earlier legal step.
                let mut prefix = input.clone();
                prefix.actions.pop();
                if !prefix.actions.is_empty() {
                    let prefix = execute_fixture_with_path(
                        build_fixture(&prefix, pack.clone()).unwrap(),
                        &prefix,
                        path,
                    )
                    .unwrap();
                    assert_eq!(prefix.report.category, CaseCategory::Legal);
                    assert!(prefix.report.replay_checked);
                }
                continue;
            }
            Err(error) => panic!("{path:?}: {error:?}\n{source}"),
        };
        assert_eq!(
            result.report.category,
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{path:?}: {:?}\n{source}",
            result.report
        );
        assert_eq!(
            result.report.outcomes.len(),
            input.actions.len(),
            "{:?}",
            result.report
        );
        assert!(
            result.report.outcomes[..input.actions.len() - 1]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    proto::ActionResult::Committed | proto::ActionResult::Suspended
                )),
            "{:?}",
            result.report
        );
        if legal {
            assert!(result.report.replay_checked);
        } else {
            assert_eq!(
                result.report.outcomes.last().unwrap().result(),
                proto::ActionResult::Rejected
            );
            assert_ne!(result.report.diagnostic.as_deref(), Some("no_priority"));
        }
        last = Some(result);
    }
    last.unwrap()
}

fn facts(source: &str) -> String {
    let result = run(source, true);
    let input = elaborate_input(
        parse_input(source, "review.mtg").unwrap(),
        result.fixture.engine.card_pack(),
    )
    .unwrap();
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn keyword(result: &ExecutedFixture, alias: &str, name: &str, present: bool) {
    let engine = &result.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &result.lineages);
    let id = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for(name)
        .unwrap();
    assert_eq!(
        engine
            .current_characteristics(aliases[alias])
            .unwrap()
            .keywords
            .contains(&id),
        present
    );
}

fn detain_restrictions(source: &str, ordinal: u32) {
    let action_source = source.split_once("actions {").unwrap().1;
    let marker = if action_source.contains("  A cast @remove") {
        "  A cast @remove"
    } else {
        "  A cast \"Fell\""
    };
    let prefix = action_source.split_once(marker).unwrap().0;
    let probe = "card @probe { name = \"Generic Detain Combat Probe\"; types = [creature]; power = 1; toughness = 5; }";
    let source = if source.contains("definitions {") {
        source.replacen("definitions {", &format!("definitions {{\n {probe}"), 1)
    } else {
        source.replacen("state {", &format!("definitions {{ {probe} }}\nstate {{"), 1)
    }
    .replace("state {", "state {\n card @probe as $probe { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }");
    run(
        &actions(
            &source,
            &format!("{prefix} A pass priority; B activate $victim ability printed {ordinal};"),
        ),
        false,
    );
    run(
        &actions(
            &source,
            &format!("{prefix} A attack [$probe] at B hold; B block [$victim -> $probe];"),
        ),
        false,
    );
    run(
        &actions(
            &source,
            &format!("{prefix} A attack [] at B; B attack [$victim] at A;"),
        ),
        false,
    );
}

pub(crate) fn justiciar_all_cardinalities_restrictions_and_expiration() {
    assert_case(
        JUSTICIAR,
        include_str!("../../../compliance/cases/sets/RTR/azorius-justiciar.check"),
        ExecutionPath::Native,
    );
}

pub(crate) fn justiciar_all_cardinalities_restrictions_and_expiration_player_view() {
    assert_case(
        JUSTICIAR,
        include_str!("../../../compliance/cases/sets/RTR/azorius-justiciar.check"),
        ExecutionPath::PlayerView,
    );
}

pub(crate) fn justiciar_rejects_own_creatures() {
    let source = JUSTICIAR.replace(
        "choice 0 = [$victim, $other]",
        "choice 0 = [$victim, $attacker]",
    );
    let prefix = source
        .split_once("actions {")
        .unwrap()
        .1
        .split_once("  A cast \"Fell\"")
        .unwrap()
        .0;
    let prefix = prefix.split_once("A choose for $subject").unwrap().0;
    run(
        &actions(
            &source,
            &format!("{prefix} A choose for $subject choice 0 = [$victim, $attacker];"),
        ),
        false,
    );
}

pub(crate) fn skywatch_flying_detain_and_expiration() {
    assert_case(
        SKYWATCH,
        include_str!("../../../compliance/cases/sets/RTR/isperia-s-skywatch.check"),
        ExecutionPath::Native,
    );
}

pub(crate) fn skywatch_flying_detain_and_expiration_player_view() {
    assert_case(
        SKYWATCH,
        include_str!("../../../compliance/cases/sets/RTR/isperia-s-skywatch.check"),
        ExecutionPath::PlayerView,
    );
}

pub(crate) fn skywatch_detain_restrictions() {
    detain_restrictions(SKYWATCH, 2);
}

pub(crate) fn skyknight_detains_noncreatures_and_rejects_lands() {
    assert_case(
        SKYKNIGHT,
        include_str!("testdata/lyev-skyknight-probe.check"),
        ExecutionPath::Native,
    );
}

pub(crate) fn skyknight_detains_noncreatures_and_rejects_lands_player_view() {
    assert_case(
        SKYKNIGHT,
        include_str!("testdata/lyev-skyknight-probe.check"),
        ExecutionPath::PlayerView,
    );
}

pub(crate) fn skyknight_detain_restrictions() {
    detain_restrictions(SKYKNIGHT, 2);
}

pub(crate) fn skyknight_noncreature_activation_and_land_restrictions() {
    let prefix = SKYKNIGHT
        .split_once("actions {")
        .unwrap()
        .1
        .split_once("  A cast \"Fell\" as $remove_subject")
        .unwrap()
        .0;
    run(
        &actions(
            SKYKNIGHT,
            &format!("{prefix} A pass priority; B activate $artifact ability printed 1;"),
        ),
        false,
    );
    let land = SKYKNIGHT.replace("\"Marble Chalice\"", "\"Darksteel Citadel\"");
    let prefix = prefix.split_once("A choose for $noncreature").unwrap().0;
    run(
        &actions(
            &land,
            &format!("{prefix} A choose for $noncreature choice 0 = $artifact;"),
        ),
        false,
    );
}

pub(crate) fn spirit_unblockability_detain_and_expiration() {
    assert_case(
        SPIRIT,
        include_str!("../../../compliance/cases/sets/RTR/soulsworn-spirit.check"),
        ExecutionPath::Native,
    );
}

pub(crate) fn spirit_unblockability_detain_and_expiration_player_view() {
    assert_case(
        SPIRIT,
        include_str!("../../../compliance/cases/sets/RTR/soulsworn-spirit.check"),
        ExecutionPath::PlayerView,
    );
}

pub(crate) fn spirit_detain_restrictions() {
    detain_restrictions(SPIRIT, 2);
}

pub(crate) fn drawbridge_grant_is_captured_controller_only_and_temporary() {
    let active = actions(
        BRIDGE,
        "A cast $first; A cast $second; A activate $bridge ability printed 2;",
    );
    let result = run(&active, true);
    for alias in ["bridge", "first", "second"] {
        keyword(&result, alias, "Haste", true);
    }
    keyword(&result, "bridge", "Defender", true);
    run(
        &actions(BRIDGE, "A cast $first; A attack [$first] at B;"),
        false,
    );
    run(&actions(BRIDGE, "A attack [$bridge] at B;"), false);
    run(
        &actions(
            BRIDGE,
            "A activate $bridge ability printed 2; A activate $bridge ability printed 2;",
        ),
        false,
    );
    run(
        &actions(
            &BRIDGE.replace(
                "zone = battlefield; tapped = false; controlled_since = before_current_turn;",
                "zone = hand;",
            ),
            "A cast $bridge; A activate $bridge ability printed 2;",
        ),
        false,
    );
    let source = BRIDGE.replace(
        "state {",
        r#"state {
  card "Memnite" as $opponent { owner = B; controller = B; zone = battlefield; }
  card "Memnite" as $late { owner = A; zone = hand; }
  card "Forest" as $draw { owner = B; zone = library; }"#,
    );
    let result = run(
        &actions(
            &source,
            "A cast $first; A activate $bridge ability printed 2; A cast $late;",
        ),
        true,
    );
    keyword(&result, "opponent", "Haste", false);
    keyword(&result, "late", "Haste", false);
    let result = run(
        &actions(
            &source,
            "A cast $first; A activate $bridge ability printed 2; A attack [] at B; B attack [] at A;",
        ),
        true,
    );
    keyword(&result, "first", "Haste", false);
    keyword(&result, "bridge", "Haste", false);
}

pub(crate) fn confluence_repeats_life_and_exile_but_requires_exactly_three_modes() {
    let text = facts(&actions(
        CONFLUENCE,
        "A cast $repeat choosing { mode_group 1 = [mode 3, mode 3, mode 3]; };",
    ));
    assert!(text.contains("A.life = 35;"), "{text}");
    for modes in ["mode 1, mode 1", "mode 1, mode 1, mode 1, mode 1"] {
        run(
            &actions(
                CONFLUENCE,
                &format!("A cast $repeat choosing {{ mode_group 1 = [{modes}]; }};"),
            ),
            false,
        );
    }
    let source = CONFLUENCE.replace("state {", "state {\n card \"Seal of Cleansing\" as $second { owner = A; controller = A; zone = battlefield; }\n card \"Seal of Cleansing\" as $third { owner = B; controller = B; zone = battlefield; }");
    let text = facts(&actions(
        &source,
        "A cast $repeat choosing { mode_group 1 = [mode 2, mode 2, mode 2]; target_group 1 = [$target]; target_group 2 = [$second]; target_group 3 = [$third]; };",
    ));
    for alias in ["target", "second", "third"] {
        assert!(text.contains(&format!("${alias}.zone = exile;")), "{text}");
    }
    run(
        &actions(
            CONFLUENCE,
            "A cast $repeat choosing { mode_group 1 = [mode 1, mode 2, mode 3]; target_group 1 = [$bridge]; };",
        ),
        false,
    );
}

pub(crate) fn scavenge_requires_graveyard_mana_and_sorcery_timing() {
    let activation = "A activate $source ability printed 2 targeting $target;";
    run(
        &actions(
            &SCORPION.replace("zone = A.graveyard", "zone = battlefield"),
            activation,
        ),
        false,
    );
    run(
        &actions(&SCORPION.replace("black: 1", "black: 0"), activation),
        false,
    );
    run(
        &actions(
            &SCORPION
                .replace("phase = precombat_main", "phase = beginning; step = upkeep")
                .replace("step = upkeep; step = none", "step = upkeep"),
            activation,
        ),
        false,
    );
    let text = facts(&actions(SCORPION, activation));
    assert!(text.contains("$source.zone = exile;"));
    assert!(text.contains("$target.counter[\"+1/+1\"] = 2;"));
    run(
        &actions(SCORPION, &format!("{activation} {activation}")),
        false,
    );
}

pub(crate) fn cankerbloom_requires_one_mode_payment_and_sacrifice_and_allows_empty_proliferate() {
    let activation = "A activate $artifact_mode ability printed 1 choosing { sacrifice = $artifact_mode; mode_group 1 = [mode 1]; target_group 1 = [$artifact]; };";
    run(
        &actions(&BLOOM.replace("colorless: 3", "colorless: 0"), activation),
        false,
    );
    run(
        &actions(BLOOM, &activation.replace("[mode 1]", "[mode 1, mode 2]")),
        false,
    );
    run(
        &actions(BLOOM, &activation.replace("[$artifact]", "[$enchantment]")),
        false,
    );
    let source = BLOOM.replace("[$marked, B]", "[]");
    let text = facts(&source);
    assert!(text.contains("$marked.counter[\"charge\"] = 2;"));
    assert!(text.contains("B.counter[\"poison\"] = 1;"));
    let text = facts(&BLOOM.replace("[$marked, B]", "[B]"));
    assert!(text.contains("$marked.counter[\"charge\"] = 2;"));
    assert!(text.contains("B.counter[\"poison\"] = 2;"));
}

pub(crate) fn justiciar_detain_restrictions() {
    detain_restrictions(JUSTICIAR, 2);
}

pub(crate) fn canonical_confluence_tokens_have_vigilance() {
    let text = facts(CONFLUENCE);
    for expected in include_str!("../../../compliance/cases/sets/C15/righteous-confluence.check")
        .lines()
        .filter(|line| !line.is_empty())
    {
        assert!(
            text.lines().any(|line| line == expected),
            "missing {expected}: {text}"
        );
    }
}

pub(crate) fn canonical_scorpion_deathtouch_and_scavenge() {
    let text = facts(SCORPION);
    assert!(text.contains("$blocker.zone = B.graveyard;"));
    assert!(text.contains("$target.counter[\"+1/+1\"] = 2;"));
}

pub(crate) fn canonical_bloom_increments_every_existing_counter_kind() {
    let text = facts(BLOOM);
    for expected in include_str!("../../../compliance/cases/sets/ONE/cankerbloom.check")
        .lines()
        .filter(|line| !line.is_empty())
    {
        assert!(
            text.lines().any(|line| line == expected),
            "missing {expected}: {text}"
        );
    }
}

fn assert_case(source: &str, check: &str, path: ExecutionPath) {
    let result = run_paths(source, true, &[path]);
    let input = elaborate_input(
        parse_input(source, "review.mtg").unwrap(),
        result.fixture.engine.card_pack(),
    )
    .unwrap();
    let text = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
    for expected in check.lines().filter(|line| !line.is_empty()) {
        assert!(
            text.lines().any(|line| line == expected),
            "missing {expected}: {text}"
        );
    }
}
