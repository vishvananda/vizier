//! Recipient impact: these cards compose the existing static selector, keyword,
//! freerunning, hybrid cost, entry trigger, incubate and transform owners.
//! The assigned set cases and selected positive/negative foundations cover
//! combat, casting, target choice and token transformation. No shared shape
//! changes. Native evidence does not certify `PlayerView` admission; recipient
//! support remains unverified on this worker base.
//! Static eligibility is observed through the existing
//! `vizier_magic::MagicEngine::current_characteristics` rules API.
//! Reference pairs include `foundation.combat.flying_defender_blocks_flying`
//! and `foundation.combat.flying_rejects_ground_blocker`,
//! `foundation.casting.freerunning_assassin` and
//! `foundation.casting.freerunning_blocked`, and
//! `foundation.effects.incubate_transform` with
//! `foundation.effects.transform_single_faced_near_miss`.
//! The imported set cases exercise initial characteristics, casting and target
//! decisions, the legend choice, zone departure, and token resolution.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, parse_input,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

macro_rules! source {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}
const GUARDIAN: &str = include_str!("testdata/serra-s-guardian-probe.mtg");
const ACHILLES: &str = source!("ACR/achilles-davenport");
const HERALD: &str = source!("MOC/herald-of-hoofbeats");
const HISTORIAN: &str = source!("STX/blade-historian");
const PERFECTION: &str = source!("MOM/sculpted-perfection");
const AWAKENING: &str = source!("MOM/phyrexian-awakening");
const TANGLEWURM: &str = include_str!("testdata/bellowing-tanglewurm-probe.mtg");

fn run(source: &str, legal: bool) -> ExecutedFixture {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Serra's Guardian",
            "Achilles Davenport",
            "Merfolk Assassin",
            "Thelonite Monk",
            "Herald of Hoofbeats",
            "Blade Historian",
            "Sculpted Perfection",
            "Phyrexian Awakening",
            "Phyrexian Monitor",
            "Glory Seeker",
            "Viridian Corrupter",
            "Bellowing Tanglewurm",
            "Grizzly Bears",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "lord-counterexample.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut result = execute_fixture(build_fixture(&input, pack).unwrap(), &input)
        .unwrap_or_else(|error| panic!("{error}\n{source}"));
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
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    let committed = input.actions.len() - usize::from(!legal);
    assert!(
        result.report.outcomes[..committed]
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
        assert_ne!(result.report.diagnostic.as_deref(), Some("no_priority"));
    }
    result.fixture.objects = crate::observe::live_aliases(&result.fixture.engine, &result.lineages);
    result
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn keyword(result: &ExecutedFixture, alias: &str, name: &str, expected: bool) {
    let engine = &result.fixture.engine;
    let id = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for(name)
        .unwrap();
    let current = engine
        .current_characteristics(result.fixture.objects[alias])
        .unwrap();
    assert_eq!(current.keywords.contains(&id), expected, "{alias}: {name}");
}

fn stats(result: &ExecutedFixture, alias: &str, expected: (i64, i64)) {
    let current = result
        .fixture
        .engine
        .current_characteristics(result.fixture.objects[alias])
        .unwrap();
    assert_eq!(
        (
            current.power.unwrap().get(),
            current.toughness.unwrap().get()
        ),
        expected,
        "{alias}"
    );
}

fn add_definition(source: &str, definition: &str) -> String {
    if source.contains("definitions {") {
        source.replacen("definitions {", &format!("definitions {{ {definition}"), 1)
    } else {
        source.replacen(
            "state {",
            &format!("definitions {{ {definition} }}\nstate {{"),
            1,
        )
    }
}

fn add_state(source: &str, state: &str) -> String {
    source.replace("state {", &format!("state {{ {state}"))
}

pub(crate) fn keyword_selection_and_blocking() {
    let guardian = add_state(
        GUARDIAN,
        "card \"Grizzly Bears\" as $opponent { owner = B; controller = B; zone = battlefield; }",
    );
    let result = run(&actions(&guardian, "A pass priority;"), true);
    for (alias, flying, vigilance) in [
        ("guardian", true, true),
        ("other", false, true),
        ("opponent", false, false),
    ] {
        keyword(&result, alias, "Flying", flying);
        keyword(&result, alias, "Vigilance", vigilance);
    }
    run(
        &actions(
            &guardian,
            "A attack [$guardian] at B hold; B block [$opponent -> $guardian];",
        ),
        false,
    );
    let reach = add_definition(
        &guardian,
        "card @reach { name = \"Generic Reach\"; types = [creature]; power = 0; toughness = 6; oracle_text = \"Reach\"; }",
    );
    let reach = add_state(
        &reach,
        "card @reach as $reach { owner = B; controller = B; zone = battlefield; }",
    );
    run(
        &actions(
            &reach,
            "A attack [$guardian] at B hold; B block [$reach -> $guardian];",
        ),
        true,
    );

    let herald = add_definition(
        HERALD,
        "card @human { name = \"Generic Human\"; types = [creature]; power = 1; toughness = 5; }",
    );
    let herald = add_state(
        &herald,
        "card @human as $human { owner = A; controller = A; zone = battlefield; } card \"Knight of the Keep\" as $opponent { owner = B; controller = B; zone = battlefield; }",
    );
    let result = run(&actions(&herald, "A pass priority;"), true);
    for (alias, expected) in [
        ("herald", true),
        ("knight", true),
        ("human", false),
        ("opponent", false),
    ] {
        keyword(&result, alias, "Horsemanship", expected);
    }
    // Flying is insufficient for both the printed and the granted keyword.
    let flying = add_definition(
        &herald,
        "card @flyer { name = \"Generic Flyer\"; types = [creature]; power = 0; toughness = 5; oracle_text = \"Flying\"; }",
    );
    let flying = add_state(
        &flying,
        "card @flyer as $flyer { owner = B; controller = B; zone = battlefield; }",
    );
    for alias in ["herald", "knight"] {
        run(
            &actions(
                &flying,
                &format!("A attack [${alias}] at B hold; B block [$flyer -> ${alias}];"),
            ),
            false,
        );
    }
    run(HERALD, true);

    let tangle = add_state(
        TANGLEWURM,
        "card \"Grizzly Bears\" as $opponent { owner = B; controller = B; zone = battlefield; }",
    );
    let result = run(&actions(&tangle, "A pass priority;"), true);
    for (alias, expected) in [
        ("tanglewurm", true),
        ("green", true),
        ("blue", false),
        ("opponent", false),
    ] {
        keyword(&result, alias, "Intimidate", expected);
    }
    for alias in ["tanglewurm", "green"] {
        run(
            &actions(
                &tangle,
                &format!("A attack [${alias}] at B hold; B block [$red_blocker -> ${alias}];"),
            ),
            false,
        );
    }
    run(TANGLEWURM, true);
}

pub(crate) fn attacker_filters_costs_and_tokens() {
    achilles_costs_and_menace();
    historian_only_grants_to_attackers();
    incubators_transform_and_track_the_enchantment();
}

fn achilles_costs_and_menace() {
    let initial = run(&actions(ACHILLES, "A pass priority;"), true);
    stats(&initial, "ready", (3, 3));
    stats(&initial, "assassin", (2, 3));
    let pending = run(
        &ACHILLES.replace("  A choose for $ready choice 0 = $subject;", ""),
        true,
    );
    stats(&pending, "subject", (4, 4));
    stats(&pending, "ready", (4, 4));
    let result = run(ACHILLES, true);
    stats(&result, "subject", (3, 3));
    stats(&result, "assassin", (2, 3));
    stats(&result, "attacker", (2, 5)); // Controller matters, not ownership.
    stats(&result, "cleric", (1, 2));
    stats(&result, "opponent", (1, 2));
    keyword(&result, "subject", "Menace", true);
    run(
        &actions(
            ACHILLES,
            "A cast $subject choosing { mode_group 1 = [mode 2]; };",
        ),
        false,
    );
    let no_black = ACHILLES.replace(
        "card \"Swamp\" as $a_swamp_1",
        "card \"Island\" as $a_swamp_1",
    );
    assert_ne!(no_black, ACHILLES);
    let unpaid = no_black.replace("  A choose for $ready choice 0 = $subject;", "");
    run(&unpaid, false);
    let ready = ACHILLES.replace(
        "zone = hand;",
        "controller = A; zone = battlefield; controlled_since = before_current_turn;",
    );
    let ready = ready.replace("  card \"Achilles Davenport\" as $ready { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }", "");
    let ready = add_state(
        &ready,
        r#"card "Merfolk Assassin" as $second { owner = B; controller = B; zone = battlefield; }"#,
    );
    run(
        &actions(
            &ready,
            "A attack [$subject] at B hold; B block [$opponent -> $subject];",
        ),
        false,
    );
    run(
        &actions(
            &ready,
            "A attack [$subject] at B hold; B block [$opponent -> $subject, $second -> $subject];",
        ),
        true,
    );
}

fn historian_only_grants_to_attackers() {
    let historian = add_state(
        HISTORIAN,
        "card \"Grizzly Bears\" as $opponent { owner = B; controller = B; zone = battlefield; }",
    );
    let initial = run(&actions(&historian, "A pass priority;"), true);
    for alias in ["historian", "attacker", "nonattacker", "opponent"] {
        keyword(&initial, alias, "Double strike", false);
    }
    let attacking = run(
        &actions(&historian, "A attack [$historian, $attacker] at B hold;"),
        true,
    );
    for (alias, expected) in [
        ("historian", true),
        ("attacker", true),
        ("nonattacker", false),
        ("opponent", false),
    ] {
        keyword(&attacking, alias, "Double strike", expected);
    }
    let settled = run(&historian, true);
    for alias in [
        "historian",
        "attacker",
        "nonattacker",
        "subject",
        "opponent",
    ] {
        keyword(&settled, alias, "Double strike", false);
    }
    // A blocker controlled by the Historian's controller still gains nothing.
    let defending = historian.replace("active = A", "active = B").replace(
        "as $opponent { owner = B; controller = B; zone = battlefield; }",
        "as $opponent { owner = B; controller = B; zone = battlefield; controlled_since = before_current_turn; }");
    let blocked = run(
        &actions(
            &defending,
            "B attack [$opponent] at A hold; A block [$attacker -> $opponent];",
        ),
        true,
    );
    keyword(&blocked, "attacker", "Double strike", false);
    // The empty declared pool keeps default completion from paying, so the
    // cast pays from the lands.
    let lands_only = add_state(HISTORIAN, "mana A = { red: 0 };");
    for (from, to) in [("Plains", "Mountain"), ("Mountain", "Plains")] {
        let one_color = lands_only.replace(
            &format!("card \"{from}\" as $a_"),
            &format!("card \"{to}\" as $a_"),
        );
        assert_ne!(one_color, lands_only);
        run(&one_color, true);
    }
    let last = "card \"Plains\" as $a_plains_2 { owner = A; controller = A; zone = battlefield; }";
    assert!(lands_only.contains(last));
    run(
        &actions(&lands_only.replace(last, ""), "A cast $subject;"),
        false,
    );
}

fn incubators_transform_and_track_the_enchantment() {
    for (source, size) in [(PERFECTION, 2), (AWAKENING, 4)] {
        let front = run(
            &actions(
                source,
                "A cast $subject hold; A pass priority; B pass priority; A pass priority; B pass priority;",
            ),
            true,
        );
        let token = front.fixture.objects["created_token_1"];
        assert!(
            !front
                .fixture
                .engine
                .current_characteristics(token)
                .unwrap()
                .type_line
                .card_types
                .contains(
                    &front
                        .fixture
                        .engine
                        .card_pack()
                        .catalog()
                        .registries
                        .card_types
                        .id_for("Creature")
                        .unwrap()
                )
        );
        keyword(&front, "created_token_1", "Vigilance", false);
        let result = run(source, true);
        stats(
            &result,
            "created_token_1",
            (if size == 2 { 3 } else { 4 }, if size == 2 { 3 } else { 4 }),
        );
        keyword(&result, "created_token_1", "Vigilance", size == 4);
        keyword(&result, "phyrexian", "Vigilance", size == 4);
        keyword(&result, "human", "Vigilance", false);
        keyword(&result, "opponent", "Vigilance", false);
        // The activation is paid; casting the enchantment alone is insufficient.
        let unpaid = source.replace("colorless: 4", "colorless: 2");
        run(
            &actions(
                &unpaid,
                "A cast $subject hold; A pass priority; B pass priority; A pass priority; B pass priority; A activate $created_token_1 ability printed 1;",
            ),
            false,
        );
        let removal = add_definition(
            source,
            "card @remove { name = \"Generic Enchantment Removal\"; types = [instant]; oracle_text = \"Destroy target enchantment.\"; }",
        );
        let departed = run(
            &actions(
                &removal,
                "A cast $subject hold; A pass priority; B pass priority; A pass priority; B pass priority; A activate $created_token_1 ability printed 1; A cast @remove as $remove targeting $subject;",
            ),
            true,
        );
        stats(&departed, "created_token_1", (size, size));
        stats(&departed, "phyrexian", (2, 2));
        keyword(&departed, "created_token_1", "Vigilance", false);
        keyword(&departed, "phyrexian", "Vigilance", false);
    }
}
