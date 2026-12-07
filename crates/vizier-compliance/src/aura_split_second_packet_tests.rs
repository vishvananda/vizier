use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const INK: &str = include_str!("testdata/sets-ODY-immobilizing-ink-mutation.mtg");
const NET: &str = include_str!("testdata/sets-LRW-zephyr-net-mutation.mtg");
const BONDS: &str = include_str!("../../../compliance/cases/sets/ORI/suppression-bonds.mtg");
const INDESTRUCTIBLE: &str = include_str!("testdata/sets-M10-indestructibility-mutation.mtg");
const GRIP: &str = include_str!("testdata/sets-TSP-krosan-grip-mutation.mtg");
const INVOCATION: &str = include_str!("testdata/sets-TSP-stonewood-invocation-mutation.mtg");
const DEATH: &str = include_str!("testdata/sets-TSP-sudden-death-mutation.mtg");
const SHOCK: &str = include_str!("testdata/sets-TSP-sudden-shock-mutation.mtg");
const NAMES: &[&str] = &[
    "Immobilizing Ink",
    "Zephyr Net",
    "Suppression Bonds",
    "Hedron Crawler",
    "Bottle Gnomes",
    "Balduvian Bears",
    "Sol Ring",
    "Tree of Tales",
    "Demystify",
    "Indestructibility",
    "Krosan Grip",
    "Stonewood Invocation",
    "Sudden Death",
    "Sudden Shock",
    "Grizzly Bears",
    "Wastes",
    "Spatial Contortion",
    "Refocus",
    "Ornithopter",
    "Darksteel Gargoyle",
    "Urza's Bauble",
    "Seal of Cleansing",
    "Shatter",
    "Stone Rain",
    "Disfigure",
    "Murder",
    "Plains",
    "Island",
    "Swamp",
    "Mountain",
    "Forest",
];

fn run(source: &str, rejected: bool) -> ExecutedFixture {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| CasePackCompiler::for_named_cards(NAMES).unwrap());
    let parsed = parse_input(source, "aura-split-second-packet.mtg").unwrap();
    let names = NAMES
        .iter()
        .map(|name| (*name).to_owned())
        .collect::<Vec<_>>();
    let pack = compiler
        .compile_fixture_with_candidates(&parsed, &names)
        .unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    assert_eq!(
        result.report.category,
        if rejected {
            CaseCategory::Illegal
        } else {
            CaseCategory::Legal
        },
        "{:?}",
        result.report
    );
    assert!(
        result.report.outcomes[..input.actions.len() - 1]
            .iter()
            .all(|outcome| outcome.result() == proto::ActionResult::Committed),
        "{:?}",
        result.report
    );
    assert_eq!(
        result.report.outcomes.last().unwrap().result(),
        if rejected {
            proto::ActionResult::Rejected
        } else {
            proto::ActionResult::Committed
        }
    );
    if rejected {
        assert_ne!(result.report.diagnostic.as_deref(), Some("no_priority"));
        assert_ne!(result.report.diagnostic.as_deref(), Some("sorcery_timing"));
    } else {
        assert!(result.report.replay_checked);
    }
    result
}

fn actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{\n{actions}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn facts(source: &str) -> String {
    let result = run(source, false);
    let parsed = parse_input(source, "aura-split-second-packet.mtg").unwrap();
    let input = elaborate_input(parsed, result.fixture.engine.card_pack()).unwrap();
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn keyword(result: &ExecutedFixture, alias: &str, name: &str, present: bool) {
    let engine = &result.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &result.lineages);
    let current = engine.current_characteristics(aliases[alias]).unwrap();
    let id = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for(name)
        .unwrap();
    assert_eq!(current.keywords.contains(&id), present);
}

pub(crate) fn ink_requires_controller_mana_and_discard_and_skips_only_normal_untap() {
    let text = facts(INK);
    assert!(text.contains("$subject.tapped = false;"));
    assert!(text.contains("$discard.zone = B.graveyard;"));
    run(
        &INK.replace("mana B = { colorless: 1 };", "mana B = { colorless: 0 };"),
        true,
    );
    run(&INK.replace("choosing { discard = $discard; }", ""), true);
    run(
        &actions(
            INK,
            "A cast $ink targeting $subject; A activate $subject ability printed 1 choosing { discard = $discard; };",
        ),
        true,
    );
    let repeated = INK.replace("mana B = { colorless: 1 };", "mana B = { colorless: 2 };")
        .replace("state {", "state {\n card \"Urza's Bauble\" as $second_discard { owner = B; controller = B; zone = B.hand; }");
    let repeated = actions(
        &repeated,
        "A cast $ink targeting $subject; A pass priority; B activate $subject ability printed 1 choosing { discard = $discard; }; A pass priority; B activate $subject ability printed 1 choosing { discard = $second_discard; };",
    );
    let text = facts(&repeated);
    assert!(text.contains("$discard.zone = B.graveyard;"));
    assert!(text.contains("$second_discard.zone = B.graveyard;"));
    let ending = INK.replace("state {", "state {\n turn { number = 2; active = A; phase = postcombat_main; step = none; upcoming = [B, A]; }\n priority { holder = A; started_with = A; passed = []; }\n card \"Balduvian Bears\" as $unenchanted { owner = B; controller = B; zone = battlefield; tapped = true; }");
    let skipped = actions(
        &ending,
        "A cast $ink targeting $subject; A pass priority; B pass priority; A pass priority; B pass priority;",
    );
    let text = facts(&skipped);
    assert!(text.contains("$subject.tapped = true;"), "{text}");
    assert!(text.contains("$unenchanted.tapped = false;"), "{text}");
    let external = INK
        .replace("blue: 1, colorless: 2", "blue: 2, white: 1, colorless: 2")
        .replace(
            "state {",
            "state {\n card \"Ornithopter\" as $drawn { owner = A; zone = library; }",
        );
    let text = facts(&actions(
        &external,
        "A cast $ink targeting $subject; A cast \"Refocus\" as $untap targeting $subject;",
    ));
    assert!(text.contains("$subject.tapped = false;"));
    run(
        &actions(
            &external,
            "A cast $ink targeting $subject; A cast \"Demystify\" as $remove targeting $ink; A pass priority; B activate $subject ability printed 1 choosing { discard = $discard; };",
        ),
        true,
    );
}

pub(crate) fn net_grants_both_keywords_and_rejects_attacks_and_noncreatures() {
    let result = run(NET, false);
    keyword(&result, "subject", "Flying", true);
    keyword(&result, "subject", "Defender", true);
    let own = NET.replace("owner = B; controller = B", "owner = A; controller = A");
    run(
        &actions(
            &own,
            "A cast $aura targeting $subject; A attack [$subject] at B;",
        ),
        true,
    );
    let artifact = NET.replace(
        "card \"Balduvian Bears\" as $subject",
        "card \"Urza's Bauble\" as $subject",
    );
    run(
        &actions(&artifact, "A cast $aura targeting $subject;"),
        true,
    );
    let removed = own.replace("blue: 1, colorless: 1", "blue: 1, white: 1, colorless: 1");
    let source = actions(
        &removed,
        "A cast $aura targeting $subject; A cast \"Demystify\" as $remove targeting $aura; A attack [$subject] at B;",
    );
    let result = run(&source, false);
    keyword(&result, "subject", "Flying", false);
    keyword(&result, "subject", "Defender", false);
}

#[test]
fn bonds_locks_attack_block_and_all_activations_on_nonlands() {
    run(BONDS, true);
    run(&BONDS.replace("Hedron Crawler", "Bottle Gnomes"), true);
    let own = BONDS.replace("owner = B; controller = B", "owner = A; controller = A");
    run(
        &actions(
            &own,
            "A cast $bonds targeting $subject; A attack [$subject] at B;",
        ),
        true,
    );
    let blocker = BONDS.replace("state {", "state {\n card \"Balduvian Bears\" as $attacker { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }");
    run(
        &actions(
            &blocker,
            "A cast $bonds targeting $subject; A attack [$attacker] at B hold; B block [$subject -> $attacker];",
        ),
        true,
    );
    run(&BONDS.replace("Hedron Crawler", "Sol Ring"), true);
    let land = BONDS.replace("Hedron Crawler", "Tree of Tales");
    run(&actions(&land, "A cast $bonds targeting $subject;"), true);
    let removed = BONDS.replace("mana A = { white: 1,", "mana A = { white: 2,");
    let source = actions(
        &removed,
        "A cast $bonds targeting $subject; A cast \"Demystify\" as $remove targeting $bonds; A pass priority; B activate $subject ability printed 1;",
    );
    assert!(facts(&source).contains("$subject.tapped = true;"));
}

pub(crate) fn indestructibility_protects_any_permanent_but_not_zero_toughness() {
    let text = facts(INDESTRUCTIBLE);
    assert!(text.contains("$subject.zone = battlefield;"));
    assert!(text.contains("$subject.damage = 3;"));
    let funded = INDESTRUCTIBLE.replace("white: 1,", "white: 2,");
    for (target, destroy) in [
        ("Sol Ring", "Shatter"),
        ("Forest", "Stone Rain"),
        ("Seal of Cleansing", "Demystify"),
    ] {
        let source = funded.replace(
            "card \"Balduvian Bears\" as $subject",
            &format!("card \"{target}\" as $subject"),
        );
        let source = actions(
            &source,
            &format!(
                "A cast $aura targeting $subject; A cast \"{destroy}\" as $destroy targeting $subject;"
            ),
        );
        assert!(facts(&source).contains("$subject.zone = battlefield;"));
    }
    let source = actions(
        &funded,
        "A cast $aura targeting $subject; A cast \"Disfigure\" as $shrink targeting $subject;",
    );
    let text = facts(&source);
    assert!(text.contains("$subject.zone = B.graveyard;"));
    assert!(text.contains("$aura.zone = A.graveyard;"));
    let source = actions(
        &funded,
        "A cast $aura targeting $subject; A cast \"Demystify\" as $remove targeting $aura; A cast \"Murder\" as $destroy targeting $subject;",
    );
    assert!(facts(&source).contains("$subject.zone = B.graveyard;"));
}

pub(crate) fn every_split_second_spell_blocks_spells_and_nonmana_but_allows_mana() {
    let invalid = GRIP.replace(
        "card \"Urza's Bauble\" as $artifact",
        "card \"Grizzly Bears\" as $artifact",
    );
    run(
        &actions(&invalid, "A cast $grip_artifact targeting $artifact;"),
        true,
    );
    for (source, cast) in [
        (GRIP, "A cast $grip_artifact targeting $artifact hold;"),
        (INVOCATION, "A cast $invocation targeting $subject hold;"),
        (DEATH, "A cast $spell targeting $subject hold;"),
        (SHOCK, "A cast $spell targeting B hold;"),
    ] {
        let source = source.replace("state {", "state {\n mana B = { colorless: 2 };\n card \"Sol Ring\" as $mana { owner = B; zone = battlefield; }\n card \"Bottle Gnomes\" as $ability { owner = B; zone = battlefield; }");
        run(
            &actions(
                &source,
                &format!(
                    "{cast} A pass priority; B cast \"Spatial Contortion\" as $payoff targeting $ability;"
                ),
            ),
            true,
        );
        run(
            &actions(
                &source,
                &format!("{cast} A pass priority; B activate $ability ability printed 1;"),
            ),
            true,
        );
        let legal = actions(
            &source.replace("mana B = { colorless: 2 };", "mana B = { colorless: 0 };"),
            &format!(
                "{cast} A pass priority; B activate $mana ability printed 1; B pass priority; A pass priority; A pass priority; B cast \"Spatial Contortion\" as $payoff targeting $ability;"
            ),
        );
        let text = facts(&legal);
        let life = if source.contains("set.TSP.sudden-shock") {
            18
        } else {
            20
        };
        assert!(text.contains(&format!("B.life = {life};")), "{text}");
        assert!(text.contains("$mana.tapped = true;"));
        assert!(text.contains("$payoff.zone = B.graveyard;"));
    }
}

pub(crate) fn stonewood_pump_and_shroud_both_expire_at_cleanup() {
    let active = actions(INVOCATION, "A cast $invocation targeting $subject;");
    let text = facts(&active);
    assert!(text.contains("$subject.power = 7;"));
    assert!(text.contains("$subject.toughness = 7;"));
    keyword(&run(&active, false), "subject", "Shroud", true);
    let source = INVOCATION
        .replace("green: 1, colorless: 3", "green: 1, blue: 1, colorless: 4")
        .replace("state {", "state {\n card \"Ornithopter\" as $a_draw { owner = A; zone = library; }\n zone B.library bottom_to_top { card \"Ornithopter\" as $b_bottom; card \"Ornithopter\" as $b_top; }\n card \"Island\" as $blue_payment { owner = B; zone = battlefield; }\n card \"Wastes\" as $generic_payment { owner = B; zone = battlefield; }");
    for actor in ["A", "B"] {
        let pass = if actor == "B" { "A pass priority;" } else { "" };
        run(
            &actions(
                &source,
                &format!(
                    "A cast $invocation targeting $subject; {pass} {actor} cast \"Refocus\" as $probe targeting $subject;"
                ),
            ),
            true,
        );
    }
    let text = facts(INVOCATION);
    assert!(text.contains("$subject.power = 2;"));
    assert!(text.contains("$subject.toughness = 2;"));
    keyword(&run(INVOCATION, false), "subject", "Shroud", false);
    let source = actions(
        &source,
        "A cast $invocation targeting $subject; A pass priority; B pass priority; B cast \"Refocus\" as $probe targeting $subject;",
    );
    run(&source, false);
}

pub(crate) fn sudden_death_shrinks_until_cleanup_and_kills_indestructible_creatures() {
    let active = actions(DEATH, "A cast $spell targeting $subject;");
    let text = facts(&active);
    assert!(text.contains("$subject.power = 1;"));
    assert!(text.contains("$subject.toughness = 1;"));
    let text = facts(DEATH);
    assert!(text.contains("$subject.power = 5;"));
    assert!(text.contains("$subject.toughness = 5;"));
    let source = DEATH.replace(
        "card \"Colossapede\" as $subject {",
        "card \"Darksteel Gargoyle\" as $subject { counters = {\"+1/+1\": 1};",
    );
    assert!(
        facts(&actions(&source, "A cast $spell targeting $subject;"))
            .contains("$subject.zone = B.graveyard;")
    );
}
