//! Counterexamples for the assigned Oracle cards, using the normal compiler.
use crate::*;
use vizier_protocol::vizier::test::compliance::v1 as proto;

const CENTAUR: &str = include_str!("testdata/jolrael-s-centaur-probe.mtg");
const AURAS: [(&str, &str); 7] = [
    (
        "Bonds of Quicksilver",
        include_str!("testdata/sets-SOM-bonds-of-quicksilver-mutation.mtg"),
    ),
    (
        "Flaming Sword",
        include_str!("testdata/sets-MMQ-flaming-sword-mutation.mtg"),
    ),
    (
        "Spiteful Motives",
        include_str!("testdata/sets-SOI-spiteful-motives-mutation.mtg"),
    ),
    (
        "Epic Proportions",
        include_str!("testdata/sets-LRW-epic-proportions-mutation.mtg"),
    ),
    (
        "Frantic Strength",
        include_str!("testdata/sets-DSK-frantic-strength-mutation.mtg"),
    ),
    (
        "Tiger Claws",
        include_str!("testdata/sets-MMQ-tiger-claws-mutation.mtg"),
    ),
    (
        "Feral Invocation",
        include_str!("testdata/sets-THS-feral-invocation-mutation.mtg"),
    ),
];

fn compiler(names: &[&str]) -> CasePackCompiler {
    let mut names = names.to_vec();
    names.extend(["Plains", "Island", "Swamp", "Mountain", "Forest"]);
    CasePackCompiler::for_named_cards(&names).unwrap()
}

fn with_actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{ {actions} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn run(compiler: &CasePackCompiler, source: &str, legal: bool) -> ExecutedFixture {
    let parsed = parse_input(source, "flash-aura-centaur.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{:?}",
        result.report
    );
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    if legal {
        assert!(result.report.replay_checked);
    } else {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        assert!(
            result.report.outcomes[..input.actions.len() - 1]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    proto::ActionResult::Committed | proto::ActionResult::Suspended
                ))
        );
    }
    result
}

fn facts(result: &ExecutedFixture, source: &str, expected: &[&str]) {
    let parsed = parse_input(source, "flash-aura-centaur.mtg").unwrap();
    let input = elaborate_input(parsed, result.fixture.engine.card_pack()).unwrap();
    let output = serialize_observation(&observe(result, &input).unwrap()).unwrap();
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

pub(crate) fn centaur_shroud_rejects_both_players_spells_and_abilities() {
    let compiler = compiler(&["Jolrael's Centaur"]);
    let source = CENTAUR.replace("definitions {", r#"definitions {
  card @removal { name = "Generic Removal"; types = [instant]; oracle_text = "Destroy target creature."; }
  card @pinger { name = "Generic Pinger"; types = [artifact]; oracle_text = "{T}: This artifact deals 1 damage to target creature."; }
"#).replace("state {", "state {\n  card @pinger as $pinger { owner = A; controller = A; zone = battlefield; }");
    for opponent in [false, true] {
        let source = if opponent {
            source.replace(
                "owner = A; controller = A; zone = battlefield;",
                "owner = B; controller = B; zone = battlefield;",
            )
        } else {
            source.clone()
        };
        // The target changes controller; the caster and ability controller stay A.
        let source = source.replace(
            "card @pinger as $pinger { owner = B; controller = B;",
            "card @pinger as $pinger { owner = A; controller = A;",
        );
        for action in [
            "A cast @removal as $removal targeting $centaur;",
            "A activate $pinger ability printed 1 targeting $centaur;",
        ] {
            run(&compiler, &with_actions(&source, action), false);
            // Same action is legal when the target lacks shroud.
            run(
                &compiler,
                &with_actions(
                    &source.replace(
                        "card \"Jolrael's Centaur\" as $centaur",
                        "card @blocker as $centaur",
                    ),
                    action,
                ),
                true,
            );
        }
    }
}

pub(crate) fn centaur_flanking_expires_at_cleanup() {
    let compiler = compiler(&["Jolrael's Centaur"]);
    let source = CENTAUR
        .replace(
            "definitions {",
            "definitions {\n card @draw { name = \"Generic Draw\"; types = [land]; }",
        )
        .replace(
            "state {",
            "state {\n card @draw as $draw { owner = B; zone = library; }",
        );
    let result = run(&compiler, &source, true);
    facts(
        &result,
        &source,
        &[
            "$blocker.power = 0;",
            "$blocker.toughness = 4;",
            "$flanking_blocker.power = 1;",
            "$flanking_blocker.toughness = 5;",
        ],
    );
    let source = source
        .replace(
            "[$blocker -> $centaur, $flanking_blocker -> $centaur]",
            "[$blocker -> $centaur]",
        )
        .replace(
            "  B pass priority;",
            "  B pass priority;\n B attack [] at A hold;",
        );
    let result = run(&compiler, &source, true);
    facts(
        &result,
        &source,
        &[
            "$blocker.power = 1;",
            "$blocker.toughness = 5;",
            "$centaur.zone = battlefield;",
        ],
    );
}

pub(crate) fn flash_auras_reject_noncreatures_and_end_with_the_source() {
    let compiler = compiler(&AURAS.map(|(name, _)| name));
    for (name, source) in AURAS {
        let caster = if name == "Bonds of Quicksilver" {
            "B"
        } else {
            "A"
        };
        let source = source.replace("definitions {", r#"definitions {
 card @remove { name = "Generic Aura Removal"; types = [instant]; oracle_text = "Destroy target enchantment."; }
"#);
        let cast = format!("{caster} cast $aura targeting $host;");
        let noncreature = with_actions(
            &source.replace(
                "types = [creature]; power = 2;",
                "types = [artifact]; power = 2;",
            ),
            &cast,
        );
        run(&compiler, &noncreature, false);
        let active = if caster == "A" { "B" } else { "A" };
        let removed = with_actions(
            &source,
            &format!(
                "{cast} {active} pass priority; {caster} cast @remove as $removal targeting $aura;"
            ),
        );
        let result = run(&compiler, &removed, true);
        facts(&result, &removed, &["$host.power = 2;"]);
        let engine = &result.fixture.engine;
        let host = crate::observe::live_aliases(engine, &result.lineages)["host"];
        let characteristics = engine.current_characteristics(host).unwrap();
        assert_eq!(
            characteristics.toughness.unwrap().get(),
            if matches!(name, "Bonds of Quicksilver" | "Feral Invocation") {
                3
            } else {
                2
            }
        );
        assert!(characteristics.keywords.is_empty());
        facts(
            &result,
            &removed,
            &[&format!("$aura.zone = {caster}.graveyard;")],
        );
    }
}

pub(crate) fn bonds_does_not_tap_its_host_or_prevent_spell_untapping() {
    let compiler = compiler(&["Bonds of Quicksilver"]);
    let source = AURAS[0].1.replace("definitions {", "definitions {\n card @untap { name = \"Generic Untap\"; types = [instant]; oracle_text = \"Untap target creature.\"; }");
    let untapped = with_actions(
        &source.replace("tapped = true;", "tapped = false;"),
        "B cast $aura targeting $host;",
    );
    let result = run(&compiler, &untapped, true);
    facts(&result, &untapped, &["$host.tapped = false;"]);
    let spell = with_actions(
        &source,
        "B cast $aura targeting $host; A pass priority; B cast @untap as $untap targeting $host;",
    );
    let result = run(&compiler, &spell, true);
    facts(
        &result,
        &spell,
        &["$host.tapped = false;", "$aura.zone = battlefield;"],
    );
}
