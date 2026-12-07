//! Oracle-card counterexamples supplement the packet's canonical paired cases.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const ADEPT: &str = include_str!("testdata/sets-KTK-whirlwind-adept-mutation.mtg");
const STALKER: &str = include_str!("../../../compliance/cases/sets/ISD/invisible-stalker.mtg");
const TYRANT: &str = include_str!("../../../compliance/cases/sets/XLN/carnage-tyrant.mtg");
const CAVALRY: &str = include_str!("testdata/sets-PTK-yellow-scarves-cavalry-mutation.mtg");
const GENERAL: &str = include_str!("testdata/sets-PTK-yellow-scarves-general-mutation.mtg");
const INKLING: &str = include_str!("testdata/sets-STX-inkling-summoning-mutation.mtg");
const ELEMENTAL: &str = include_str!("../../../compliance/cases/sets/STX/elemental-summoning.mtg");
const SPIRIT: &str = include_str!("../../../compliance/cases/sets/STX/spirit-summoning.mtg");

fn session() -> impl FnMut(&str, CaseCategory) -> String {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Whirlwind Adept",
        "Memnite",
        "Regeneration",
        "Dark Ritual",
        "Invisible Stalker",
        "Carnage Tyrant",
        "Yellow Scarves Cavalry",
        "Yellow Scarves General",
        "Inkling Summoning",
        "Elemental Summoning",
        "Spirit Summoning",
        "Balduvian Bears",
        "Dawn Gryff",
        "Grappling Sundew",
        "Seagraf Skaab",
        "Shu Cavalry",
        "Lure",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ])
    .expect("canonical Oracle sources");
    let mut packs = std::collections::BTreeMap::new();
    move |source, expected| {
        let parsed = parse_input(source, "hexproof-summoning-counterexample.mtg").unwrap();
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).unwrap())
            .clone();
        let input = elaborate_input(parsed, &pack).unwrap();
        let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
        assert_eq!(
            result.report.category, expected,
            "{:?}\n{source}",
            result.report
        );
        assert_eq!(
            result.report.outcomes.len(),
            input.actions.len(),
            "earlier rejection: {:?}",
            result.report
        );
        let preceding = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
        assert!(
            result.report.outcomes[..preceding]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    proto::ActionResult::Committed | proto::ActionResult::Suspended
                )),
            "{:?}",
            result.report
        );
        if expected == CaseCategory::Illegal {
            assert_eq!(
                result.report.outcomes.last().unwrap().result(),
                proto::ActionResult::Rejected
            );
        } else {
            assert!(result.report.replay_checked);
        }
        serialize_observation(&observe(&result, &input).unwrap()).unwrap()
    }
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

fn hexproof(name: &str) {
    let mut run = session();
    // Ownership deliberately differs from control: 'opponents' follows control.
    let source = format!(
        r#"
compliance = 3;
id = "test.hexproof_packet";
case = "Oracle hexproof respects spell and ability control";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {{
  card @remove {{ name = "Generic Targeted Removal"; types = [instant]; abilities {{ spell destroy_target card_type creature; }} }}
  card @pinger {{ name = "Generic Targeting Artifact"; types = [artifact]; abilities {{ activated deal_damage target 1 {{ mana_cost = []; taps_source = true; }} }} }}
}}
state {{
  card "{name}" as $subject {{ owner = B; controller = A; zone = battlefield; }}
  card @pinger as $enemy {{ owner = A; controller = B; zone = battlefield; }}
  card @pinger as $friendly {{ owner = B; controller = A; zone = battlefield; }}
}}
actions {{}}
"#
    );
    run(
        &actions(
            &source,
            "A pass priority; B cast @remove targeting $subject;",
        ),
        CaseCategory::Illegal,
    );
    run(
        &actions(
            &source,
            "A pass priority; B activate $enemy ability printed 1 targeting $subject;",
        ),
        CaseCategory::Illegal,
    );
    facts(
        &run(
            &actions(&source, "A cast @remove targeting $subject;"),
            CaseCategory::Legal,
        ),
        &["$subject.zone = B.graveyard;"],
    );
    let output = run(
        &actions(
            &source,
            "A activate $friendly ability printed 1 targeting $subject;",
        ),
        CaseCategory::Legal,
    );
    if name == "Invisible Stalker" {
        facts(&output, &["$subject.zone = B.graveyard;"]);
    } else {
        facts(
            &output,
            &["$subject.zone = battlefield;", "$subject.damage = 1;"],
        );
    }
}

pub(crate) fn adept_hexproof_uses_controller_for_spells_and_abilities() {
    crate::temporary_control_role_packet_tests::hexproof_and_hawker_restrictions_refuse_only_the_forbidden_action();
    hexproof("Whirlwind Adept");
}

pub(crate) fn stalker_hexproof_uses_controller_for_spells_and_abilities() {
    hexproof("Invisible Stalker");
}

pub(crate) fn tyrant_hexproof_uses_controller_for_spells_and_abilities() {
    hexproof("Carnage Tyrant");
    facts(
        &session()(TYRANT, CaseCategory::Legal),
        &[
            "B.life = 15;",
            "$tyrant.damage = 2;",
            "$counter.zone = B.graveyard;",
        ],
    );
}

pub(crate) fn prowess_stacks_per_instance_ignores_near_misses_and_expires() {
    let mut run = session();
    let multiple = ADEPT.replace("state {", "state {\n  card \"Whirlwind Adept\" as $other { owner = A; controller = A; zone = battlefield; }\n  card \"Whirlwind Adept\" as $enemy { owner = B; controller = B; zone = battlefield; }");
    let passes = "A pass priority; B pass priority; A pass priority; B pass priority; A pass priority; B pass priority;";
    let ordered = format!(
        r#"A cast "Regeneration" targeting $adept hold; A choose for $adept choice 0 = ordered [1, 2]; {passes} A cast "Dark Ritual" hold; A choose for $adept choice 0 = ordered [1, 2]; {passes}"#
    );
    facts(
        &run(&actions(&multiple, &ordered), CaseCategory::Legal),
        &[
            "$adept.power = 6;",
            "$adept.toughness = 4;",
            "$other.power = 6;",
            "$other.toughness = 4;",
            "$enemy.power = 4;",
            "$enemy.toughness = 2;",
        ],
    );
    facts(
        &run(
            &actions(
                ADEPT,
                r#"A cast "Memnite"; A pass priority; B cast "Dark Ritual";"#,
            ),
            CaseCategory::Legal,
        ),
        &["$adept.power = 4;", "$adept.toughness = 2;"],
    );
    // The trigger resolves above the noncreature spell, before that spell resolves.
    facts(
        &run(
            &actions(
                ADEPT,
                r#"A cast "Dark Ritual" as $spell hold; A pass priority; B pass priority; checkpoint;"#,
            ),
            CaseCategory::Legal,
        ),
        &[
            "$adept.power = 5;",
            "$adept.toughness = 3;",
            "$spell.zone = stack;",
        ],
    );
    facts(
        &run(ADEPT, CaseCategory::Legal),
        &["B.life = 14;", "$adept.power = 4;", "$adept.toughness = 2;"],
    );
}

pub(crate) fn stalker_rejects_ground_flying_and_mounted_blockers() {
    let mut run = session();
    for blocker in ["Balduvian Bears", "Dawn Gryff", "Shu Cavalry"] {
        let source = STALKER.replace(
            "card \"Balduvian Bears\" as $blocker",
            &format!("card \"{blocker}\" as $blocker"),
        );
        run(
            &actions(
                &source,
                "A attack [$stalker] at B hold; B block [$blocker -> $stalker];",
            ),
            CaseCategory::Illegal,
        );
    }
    facts(
        &run(STALKER, CaseCategory::Legal),
        &["B.life = 19;", "$blocker.damage = 0;"],
    );
}

pub(crate) fn yellow_scarves_require_mounted_blockers_and_cannot_block() {
    let mut run = session();
    for (source, alias, power) in [(CAVALRY, "cavalry", 1), (GENERAL, "general", 2)] {
        let blocker = "card \"Seagraf Skaab\" as $blocker {";
        assert!(source.contains(blocker));
        for card in ["Seagraf Skaab", "Dawn Gryff", "Grappling Sundew"] {
            let source = source.replace(blocker, &format!("card \"{card}\" as $blocker {{"));
            run(&source, CaseCategory::Illegal);
        }
        let mounted = source.replace(
            blocker,
            "card \"Shu Cavalry\" as $blocker { counters = {\"-1/-1\": 2, \"+0/+1\": 3};",
        );
        facts(
            &run(&mounted, CaseCategory::Legal),
            &[
                "B.life = 20;",
                &format!("$blocker.damage = {power};"),
                &format!("${alias}.zone = battlefield;"),
            ],
        );
        // A mounted attacker excludes rejection merely due to evasion. Swap control
        // without changing ownership, and ensure the restricted blocker is untapped.
        let defending = mounted
            .replace("owner = A; controller = A", "owner = A; controller = B")
            .replace("owner = B; controller = B", "owner = B; controller = A");
        run(
            &actions(
                &defending,
                &format!("A attack [$blocker] at B hold; B block [${alias} -> $blocker];"),
            ),
            CaseCategory::Illegal,
        );
    }
}

pub(crate) fn summoning_hybrid_payment_count_control_and_flying_are_exact() {
    let mut run = session();
    for (source, alternatives) in [
        (ELEMENTAL, ["blue: 5", "red: 5", "colorless: 5"]),
        (INKLING, ["white: 3", "black: 3", "colorless: 3"]),
        (SPIRIT, ["red: 3", "white: 3", "colorless: 3"]),
    ] {
        // Payment and controller variants cast only the Summoning. The
        // canonical Inkling fixture separately funds a flying-damage probe.
        let source = actions(source, "A cast $spell;");
        let printed_payment = source
            .lines()
            .find(|line| line.trim_start().starts_with("mana A = {"))
            .expect("summoning fixture has a mana pool");
        let with_payment =
            |mana: &str| source.replace(printed_payment, &format!("  mana A = {{ {mana} }};"));
        for mana in &alternatives[..2] {
            let source = with_payment(mana);
            let output = run(&source, CaseCategory::Legal);
            facts(
                &output,
                &[
                    "$created_token_1.controller = A;",
                    "$created_token_1.owner = A;",
                    "$spell.zone = A.graveyard;",
                ],
            );
            assert!(
                !output.contains("$created_token_2."),
                "extra token: {output}"
            );
        }
        // Paying generic mana cannot replace the hybrid colored symbols.
        run(
            &actions(&with_payment(alternatives[2]), "A cast $spell;"),
            CaseCategory::Illegal,
        );
        let opponent_cast = source.replace("owner = A; controller = A; zone = A.hand", "owner = B; controller = B; zone = B.hand")
            .replace("mana A =", "mana B =")
            .replace("A cast", "B cast")
            .replace("state {", "state {\n  turn { number = 2; active = B; phase = precombat_main; step = none; upcoming = [A, B]; }\n  priority { holder = B; started_with = B; passed = []; }");
        facts(
            &run(&opponent_cast, CaseCategory::Legal),
            &[
                "$created_token_1.owner = B;",
                "$created_token_1.controller = B;",
                "$spell.zone = B.graveyard;",
            ],
        );
    }
    facts(
        &run(INKLING, CaseCategory::Legal),
        &["$ground.damage = 1;", "$created_token_1.damage = 0;"],
    );
}
