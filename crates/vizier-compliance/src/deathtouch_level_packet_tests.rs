//! Recipient impact review: these catalog cards compose existing backup, bestow,
//! keyword, level-band, delirium and mana-payment shapes; no production shape changes.
//! Shared compiler owners are `compiler_backup`, `compiler_bestow`,
//! `compiler_leveler` and `compiler_permanent_condition`; existing engine
//! keyword, continuous-effect, bestow and payment owners supply the runtime rules.
//! Paired foundation proofs are linked in the support shards, including backup
//! self/other/expiration, bestow detachment/illegal target, leveler bands/timing,
//! delirium grants/three-types and activated self-keyword expiration. The tests
//! below exercise initial characteristics, trigger choices, zones and resolution.
//! This is native evidence; recipient admission remains unverified pending an exact
//! source-bound report from the unified integration checkout.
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
const SAIBA: &str = include_str!("testdata/saiba-cryptomancer-probe.mtg");
const KAVU: &str = source!("MOM/chomping-kavu");
const EIDOLON: &str = include_str!("testdata/baleful-eidolon-probe.mtg");
const CHANGELING: &str = include_str!("testdata/moonglove-changeling-probe.mtg");
const CUTTHROAT: &str = source!("ROE/nirkana-cutthroat");
const CULTIVATOR: &str = include_str!("testdata/deathcap-cultivator-delirium-original.mtg");
const DRONE: &str = source!("OGW/slaughter-drone");
const STUDENT: &str = include_str!("testdata/student-of-warfare-probe.mtg");

fn run(source: &str, legal: bool) -> ExecutedFixture {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Saiba Cryptomancer",
            "Chomping Kavu",
            "Baleful Eidolon",
            "Moonglove Changeling",
            "Nirkana Cutthroat",
            "Yoked Ox",
            "Ornithopter",
            "Deathcap Cultivator",
            "Slaughter Drone",
            "Wall of Ice",
            "Student of Warfare",
            "Lightning Bolt",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "deathtouch-level-packet.mtg").unwrap();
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
    let successful = input.actions.len() - usize::from(!legal);
    assert!(
        result.report.outcomes[..successful]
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
    result.fixture.objects = crate::observe::live_aliases(&result.fixture.engine, &result.lineages);
    result
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{\n{body}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn facts(result: &ExecutedFixture, source: &str, expected: &[&str]) {
    let parsed = parse_input(source, "packet.mtg").unwrap();
    let input = elaborate_input(parsed, result.fixture.engine.card_pack()).unwrap();
    let output = serialize_observation(&observe(result, &input).unwrap()).unwrap();
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

fn keyword(result: &ExecutedFixture, alias: &str, name: &str, expected: bool) {
    let id = result
        .fixture
        .engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for(name)
        .unwrap();
    let value = result
        .fixture
        .engine
        .current_characteristics(result.fixture.objects[alias])
        .unwrap();
    assert_eq!(value.keywords.contains(&id), expected, "{alias}: {name}");
}

pub(crate) fn backup_hexproof_targets_self_other_and_expires() {
    let active = run(SAIBA, true);
    keyword(&active, "cryptomancer", "Flash", true);
    keyword(&active, "cryptomancer", "Hexproof", true);
    keyword(&active, "recipient", "Flash", false);
    keyword(&active, "recipient", "Hexproof", true);
    let self_target = SAIBA.replace("choice 0 = $recipient", "choice 0 = $cryptomancer");
    let result = run(&self_target, true);
    facts(
        &result,
        &self_target,
        &[
            "$cryptomancer.counter[\"+1/+1\"] = 1;",
            "$cryptomancer.power = 1;",
            "$cryptomancer.toughness = 2;",
        ],
    );
    keyword(&result, "recipient", "Hexproof", false);
    let probe = SAIBA.replace("mana A =", "mana B = { red: 1 };\n  mana A =");
    for alias in ["recipient", "cryptomancer"] {
        let body = format!(
            "A cast $cryptomancer; A choose for $cryptomancer choice 0 = $recipient; B pass priority; A pass priority; B cast \"Lightning Bolt\" as $bolt targeting ${alias};"
        );
        run(&actions(&probe, &body), false);
    }
    let own = probe.replace("blue: 1, colorless: 1", "blue: 1, colorless: 1, red: 1");
    run(
        &actions(
            &own,
            "A cast $cryptomancer; A choose for $cryptomancer choice 0 = $recipient; B pass priority; A pass priority; B pass priority; A cast \"Lightning Bolt\" as $bolt targeting $recipient;",
        ),
        true,
    );
    let expiry = SAIBA.replace(
        "phase = precombat_main; step = none",
        "phase = ending; step = end",
    );
    let expiry = actions(
        &expiry,
        "A cast $cryptomancer; A choose for $cryptomancer choice 0 = $recipient; B pass priority; A pass priority; checkpoint; B pass priority; A pass priority;",
    );
    let result = run(&expiry, true);
    keyword(&result, "recipient", "Hexproof", false);
    keyword(&result, "cryptomancer", "Hexproof", true);
    facts(
        &result,
        &expiry,
        &[
            "turn.number = 3;",
            "$recipient.counter[\"+1/+1\"] = 1;",
            "$recipient.power = 3;",
            "$recipient.toughness = 4;",
        ],
    );
}

pub(crate) fn backup_blocker_restriction_rejects_only_the_block() {
    run(KAVU, false);
    let blocker = r#"card "Bladed Sentinel" as $small {"#;
    let larger_blocker = format!(r#"{blocker} counters = {{"+1/+1": 1}};"#);
    let larger = KAVU.replace(blocker, &larger_blocker);
    let result = run(&larger, true);
    facts(
        &result,
        &larger,
        &[
            "$recipient.counter[\"+1/+1\"] = 1;",
            "$recipient.power = 4;",
            "$recipient.toughness = 4;",
            "$recipient.zone = battlefield;",
        ],
    );
    let self_target = KAVU.replace("choice 0 = $recipient", "choice 0 = $kavu");
    let result = run(&self_target, true);
    facts(
        &result,
        &self_target,
        &[
            "$kavu.counter[\"+1/+1\"] = 1;",
            "$kavu.power = 4;",
            "$recipient.power = 3;",
        ],
    );
    let native = KAVU.replace(
        "zone = hand",
        "controller = A; zone = battlefield; controlled_since = before_current_turn",
    );
    run(
        &actions(
            &native,
            "A attack [$kavu] at B hold; B block [$small -> $kavu];",
        ),
        false,
    );
    let native_larger = native.replace(blocker, &larger_blocker);
    run(
        &actions(
            &native_larger,
            "A attack [$kavu] at B hold; B block [$small -> $kavu];",
        ),
        true,
    );
    let turn_source = KAVU.replace(
        "state {",
        "state {\n card \"Forest\" as $draw { owner = B; zone = library; }",
    );
    let expiry = actions(
        &turn_source,
        "A cast $kavu; A choose for $kavu choice 0 = $recipient; A pass priority; B pass priority; A attack [] at B; A pass priority; B pass priority; A pass priority; B pass priority; B pass priority;",
    );
    let result = run(&expiry, true);
    facts(
        &result,
        &expiry,
        &["turn.number = 2;", "$recipient.counter[\"+1/+1\"] = 1;"],
    );
    let next = expiry
        .replace(
            "owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn",
            "owner = B; controller = B; zone = battlefield; controlled_since = before_current_turn",
        )
        .replace(
            "owner = B; controller = B; zone = battlefield; }",
            "owner = A; controller = A; zone = battlefield; }",
        );
    let next = next.strip_suffix("}\n").unwrap().to_owned()
        + "B attack [$recipient] at A hold; A block [$small -> $recipient]; }\n";
    run(&next, true);
}

pub(crate) fn bestow_cost_types_detachment_and_lost_target() {
    let result = run(EIDOLON, true);
    keyword(&result, "host", "Deathtouch", true);
    let normal = actions(
        EIDOLON,
        "A cast $eidolon choosing { mode_group 1 = [mode 1]; };",
    );
    let result = run(&normal, true);
    keyword(&result, "eidolon", "Deathtouch", true);
    facts(
        &result,
        &normal,
        &[
            "$eidolon.card_types = [\"Creature\", \"Enchantment\"];",
            "$eidolon.power = 1;",
            "$eidolon.toughness = 1;",
        ],
    );
    let short = EIDOLON.replace("colorless: 4", "colorless: 3");
    run(
        &actions(
            &short,
            "A cast $eidolon choosing { mode_group 1 = [mode 2]; target_group 1 = [$host]; };",
        ),
        false,
    );
    let removal = EIDOLON
        .replace(
            "state {",
            r#"state {
  card "Dark Banishing" as $remove { owner = A; zone = hand; }"#,
        )
        .replace("black: 1, colorless: 4", "black: 2, colorless: 6");
    let detach = actions(
        &removal,
        "A cast $eidolon choosing { mode_group 1 = [mode 2]; target_group 1 = [$host]; }; A cast $remove targeting $host;",
    );
    let result = run(&detach, true);
    keyword(&result, "eidolon", "Deathtouch", true);
    facts(
        &result,
        &detach,
        &[
            "$host.zone = A.graveyard;",
            "$eidolon.zone = battlefield;",
            "$eidolon.card_types = [\"Creature\", \"Enchantment\"];",
            "$eidolon.subtypes = [\"Spirit\"];",
            "$eidolon.power = 1;",
            "$eidolon.toughness = 1;",
        ],
    );
    let lost = EIDOLON
        .replace(
            "state {",
            r#"state {
  card "Lightning Bolt" as $bolt { owner = B; zone = hand; }"#,
        )
        .replace(
            "mana A =",
            "mana B = { red: 1 };
 mana A =",
        );
    let lost = actions(
        &lost,
        "A cast $eidolon hold choosing { mode_group 1 = [mode 2]; target_group 1 = [$host]; }; A pass priority; B cast $bolt targeting $host;",
    );
    let result = run(&lost, true);
    facts(
        &result,
        &lost,
        &[
            "$eidolon.zone = battlefield;",
            "$eidolon.card_types = [\"Creature\", \"Enchantment\"];",
            "$host.zone = A.graveyard;",
        ],
    );
    keyword(&result, "eidolon", "Deathtouch", true);
}

pub(crate) fn deathtouch_activations_pay_repeat_and_expire() {
    for (source, alias, mana) in [
        (CHANGELING, "changeling", "black"),
        (DRONE, "drone", "colorless"),
    ] {
        let initial = run(&actions(source, "A pass priority;"), true);
        keyword(&initial, alias, "Deathtouch", false);
        let result = run(source, true);
        keyword(&result, alias, "Deathtouch", true);
        let repeated = source.replace(&format!("{mana}: 1"), &format!("{mana}: 2"));
        let result = run(
            &actions(
                &repeated,
                &format!(
                    "A activate ${alias} ability printed 2; A activate ${alias} ability printed 2;"
                ),
            ),
            true,
        );
        keyword(&result, alias, "Deathtouch", true);
        let short = source.replace(&format!("{mana}: 1"), &format!("{mana}: 0"));
        run(
            &actions(&short, &format!("A activate ${alias} ability printed 2;")),
            false,
        );
        let ending = source.replace("state {", "state {\n turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }\n priority { holder = A; started_with = A; passed = []; }");
        let expiry = actions(
            &ending,
            &format!(
                "A activate ${alias} ability printed 2; checkpoint; A pass priority; B pass priority;"
            ),
        );
        let result = run(&expiry, true);
        keyword(&result, alias, "Deathtouch", false);
        facts(&result, &expiry, &["turn.number = 3;"]);
    }
    let colored = DRONE.replace("colorless: 1", "black: 1");
    run(
        &actions(&colored, "A activate $drone ability printed 2;"),
        false,
    );
    for zone in ["hand", "graveyard", "library"] {
        let source = CHANGELING.replace(
            "state {",
            &format!(
                "state {{\n card \"Moonglove Changeling\" as $other {{ owner = A; zone = {zone}; }}"
            ),
        );
        let result = run(&actions(&source, "A pass priority;"), true);
        let engine = &result.fixture.engine;
        let a = engine
            .current_characteristics(result.fixture.objects["changeling"])
            .unwrap();
        let b = engine
            .current_characteristics(result.fixture.objects["other"])
            .unwrap();
        assert_eq!(a.type_line.subtypes, b.type_line.subtypes);
        assert!(a.type_line.subtypes.len() > 200);
    }
}

fn level_band(source: &str, level: usize, stats: (i64, i64), first: bool, double: bool) {
    let alias = "level_two";
    let counters = if level == 0 {
        "counters = {}".to_owned()
    } else {
        format!("counters = {{\"level\": {level}}}")
    };
    let source = source.replace("counters = {\"level\": 1}", &counters);
    let result = run(&actions(&source, "A pass priority;"), true);
    let value = result
        .fixture
        .engine
        .current_characteristics(result.fixture.objects[alias])
        .unwrap();
    assert_eq!(
        (value.power.unwrap().get(), value.toughness.unwrap().get()),
        stats
    );
    keyword(&result, alias, "First strike", first);
    keyword(&result, alias, "Double strike", double);
    keyword(
        &result,
        alias,
        "Deathtouch",
        source.contains("Nirkana") && level > 0,
    );
}

pub(crate) fn level_bands_are_inclusive_and_level_up_requires_sorcery_timing() {
    run(CUTTHROAT, true);
    run(STUDENT, true);
    for level in [0, 1, 2, 3, 4] {
        level_band(
            CUTTHROAT,
            level,
            match level {
                0 => (3, 2),
                1 | 2 => (4, 3),
                _ => (5, 4),
            },
            level >= 3,
            false,
        );
    }
    for level in [0, 1, 2, 6, 7, 8] {
        level_band(
            STUDENT,
            level,
            match level {
                0 | 1 => (1, 1),
                2..=6 => (3, 3),
                _ => (4, 4),
            },
            (2..=6).contains(&level),
            level >= 7,
        );
    }
    for source in [CUTTHROAT, STUDENT] {
        run(
            &actions(
                source,
                "A cast \"Ornithopter\" as $pending hold; A activate $level_two ability printed 1;",
            ),
            false,
        );
        for timing in [
            "turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; } priority { holder = A; started_with = A; passed = []; }",
            "turn { number = 2; active = B; phase = precombat_main; step = none; upcoming = [A, B]; } priority { holder = A; started_with = B; passed = [B]; }",
        ] {
            let late = source.replace("state {", &format!("state {{ {timing}"));
            run(
                &actions(&late, "A activate $level_two ability printed 1;"),
                false,
            );
        }
    }
}

pub(crate) fn delirium_counts_own_distinct_types_and_updates_on_spell_resolution() {
    let result = run(CULTIVATOR, true);
    keyword(&result, "fighter", "Deathtouch", true);
    let three = CULTIVATOR.replace(
        "owner = A; zone = A.graveyard; }\n  card @black_spell",
        "owner = B; zone = B.graveyard; }\n  card @black_spell",
    );
    let three = actions(&three, "A pass priority;");
    let result = run(&three, true);
    keyword(&result, "fighter", "Deathtouch", false);
    let land = "card \"Maze of Ith\" as $type_land";
    assert!(CULTIVATOR.contains(land), "printed graveyard land anchor");
    let duplicate = actions(CULTIVATOR, "A pass priority;")
        .replace(land, "card \"Urza's Bauble\" as $type_land");
    let result = run(&duplicate, true);
    keyword(&result, "fighter", "Deathtouch", false);
    let dynamic = CULTIVATOR.replace(
        "card @instant as $type_instant { owner = A; zone = A.graveyard; }",
        "card @instant as $type_instant { owner = A; zone = A.hand; }",
    );
    let before = actions(
        &dynamic,
        "A activate $black_druid ability printed 1 producing black;",
    );
    keyword(&run(&before, true), "fighter", "Deathtouch", false);
    let after = actions(
        &dynamic,
        "A activate $black_druid ability printed 1 producing black; A cast $black targeting A;",
    );
    let result = run(&after, true);
    keyword(&result, "fighter", "Deathtouch", true);
    facts(
        &result,
        &after,
        &[
            "$black.zone = A.graveyard;",
            "$black_druid.tapped = true;",
            "$green_draw.zone = A.hand;",
        ],
    );
    let retrieve = CULTIVATOR.replace("definitions {", "definitions { card @retrieve { name = \"Generic Land Retrieval\"; types = [instant]; oracle_text = \"Return target land card from your graveyard to your hand.\"; }");
    let retrieve = actions(
        &retrieve,
        "A cast @retrieve as $retrieve targeting $type_land;",
    );
    let result = run(&retrieve, true);
    keyword(&result, "fighter", "Deathtouch", false);
    facts(&result, &retrieve, &["$type_land.zone = A.hand;"]);
    run(
        &actions(
            CULTIVATOR,
            "A activate $black_druid ability printed 1 producing black; A activate $black_druid ability printed 1 producing green;",
        ),
        false,
    );
    let sick = CULTIVATOR.replace(
        "as $black_druid { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }",
        "as $black_druid { owner = A; zone = hand; }",
    ).replace("black: 0, green: 0", "black: 0, green: 1, colorless: 1");
    run(
        &actions(
            &sick,
            "A cast $black_druid; A activate $black_druid ability printed 1 producing black;",
        ),
        false,
    );
    for color in ["blue", "colorless"] {
        run(
            &actions(
                CULTIVATOR,
                &format!("A activate $black_druid ability printed 1 producing {color};"),
            ),
            false,
        );
    }
}
