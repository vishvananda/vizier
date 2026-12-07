//! Oracle-card boundaries supplement the canonical composition cases.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const SOLIFUGE: &str = include_str!("testdata/sets-GPT-giant-solifuge-mutation.mtg");
const RAM: &str = include_str!("testdata/sets-SHM-boggart-ram-gang-mutation.mtg");
const PUTREFAX: &str = include_str!("testdata/sets-SOM-putrefax-mutation.mtg");
const RAKKA: &str = include_str!("../../../compliance/cases/sets/CON/rakka-mar.mtg");
const TROOPER: &str = include_str!("../../../compliance/cases/sets/GTC/spark-trooper.mtg");
const FIRECAT: &str = include_str!("../../../compliance/cases/sets/ONS/blistering-firecat.mtg");
const HYDRA: &str = include_str!("testdata/mistcutter-hydra-probe.mtg");
const SWIFTSPEAR: &str = include_str!("testdata/sets-KTK-monastery-swiftspear-mutation.mtg");

fn actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{ {actions} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn definitions(source: &str, extra: &str) -> String {
    if source.contains("definitions {") {
        source.replacen("definitions {", &format!("definitions {{ {extra}"), 1)
    } else {
        source.replacen("state {", &format!("definitions {{ {extra} }} state {{"), 1)
    }
}

fn execute(
    compiler: &CasePackCompiler,
    source: &str,
    legal: bool,
) -> (ExecutedFixture, proto::ComplianceInput) {
    let parsed = parse_input(source, "haste-combat-packet.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let result =
        execute_fixture(fixture, &input).unwrap_or_else(|error| panic!("{error:?}\n{source}"));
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
        "{:?}\n{source}",
        result.report
    );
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
                .all(|outcome| {
                    matches!(
                        outcome.result(),
                        proto::ActionResult::Committed | proto::ActionResult::Suspended
                    )
                })
        );
    }
    (result, input)
}

fn run(compiler: &CasePackCompiler, source: &str, legal: bool) -> ExecutedFixture {
    execute(compiler, source, legal).0
}

fn facts(compiler: &CasePackCompiler, source: &str, expected: &[&str]) {
    let (result, input) = execute(compiler, source, true);
    let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

fn compiler() -> CasePackCompiler {
    CasePackCompiler::for_named_cards(&[
        "Giant Solifuge",
        "Boggart Ram-Gang",
        "Putrefax",
        "Crimson Kobolds",
        "Unsummon",
        "Rakka Mar",
        "Spark Trooper",
        "Blistering Firecat",
        "Mistcutter Hydra",
        "Monastery Swiftspear",
        "Dwarven Trader",
        "Mending Touch",
        "Urza's Bauble",
        "Mountain",
        "Forest",
        "Island",
        "Swamp",
        "Plains",
    ])
    .unwrap()
}

pub(crate) fn hybrid_payments_and_damage() {
    let compiler = compiler();
    hybrid_payments(&compiler);
    damage_and_prowess(&compiler);
}

pub(crate) fn shroud_target_boundaries() {
    shroud(&compiler());
}
pub(crate) fn morph_and_end_step_boundaries() {
    morph_and_end_steps(&compiler());
}
pub(crate) fn token_activation_boundaries() {
    token_activation(&compiler());
}
pub(crate) fn hydra_protection_boundaries() {
    hydra_protection(&compiler());
}

fn hybrid_payments(compiler: &CasePackCompiler) {
    for mana in ["red: 4", "green: 4", "red: 2, green: 2"] {
        facts(
            compiler,
            &SOLIFUGE.replace("red: 4", mana),
            &["B.life = 17;"],
        );
    }
    for mana in ["red: 3", "blue: 4"] {
        run(
            compiler,
            &actions(&SOLIFUGE.replace("red: 4", mana), "A cast $solifuge;"),
            false,
        );
    }
    facts(
        compiler,
        &RAM.replace("red: 3", "green: 3"),
        &["$blocker.counter[\"-1/-1\"] = 3;"],
    );
}

fn shroud(compiler: &CasePackCompiler) {
    let source = definitions(SOLIFUGE, r#"card @device { name = "Generic Targeted Device"; types = [artifact]; oracle_text = "{0}: Destroy target creature."; }"#)
        .replace("zone = hand;", "zone = battlefield;")
        .replace("mana A = { red: 4 };", "mana A = { red: 4, blue: 1 };\n  mana B = { blue: 1 };")
        .replace("state {", "state { card @device as $device { owner = A; controller = A; zone = battlefield; }");
    for actor in ["A", "B"] {
        let source = source.replace(
            "card @device as $device { owner = A; controller = A;",
            &format!("card @device as $device {{ owner = {actor}; controller = {actor};"),
        );
        let prefix = if actor == "B" { "A pass priority;" } else { "" };
        for action in [
            format!("{actor} cast \"Unsummon\" as $removal targeting $solifuge;"),
            format!("{actor} activate $device ability printed 1 targeting $solifuge;"),
        ] {
            run(
                compiler,
                &actions(&source, &format!("{prefix} {action}")),
                false,
            );
            let unprotected = source.replace(
                "card \"Giant Solifuge\" as $solifuge",
                "card \"Boggart Ram-Gang\" as $solifuge",
            );
            run(
                compiler,
                &actions(&unprotected, &format!("{prefix} {action}")),
                true,
            );
        }
    }
}

fn morph_and_end_steps(compiler: &CasePackCompiler) {
    let down = actions(FIRECAT, "A activate $firecat ability printed 3;");
    facts(
        compiler,
        &down,
        &[
            "$firecat.face_down = true;",
            "$firecat.power = 2;",
            "$firecat.toughness = 2;",
            "$firecat.colors = [];",
            "$firecat.subtypes = [];",
        ],
    );
    run(
        compiler,
        &actions(
            FIRECAT,
            "A activate $firecat ability printed 3; A attack [$firecat] at B;",
        ),
        false,
    );
    let up = "A activate $firecat ability printed 3; A activate $firecat ability printed 3;";
    facts(
        compiler,
        &actions(FIRECAT, up),
        &[
            "$firecat.face_down = false;",
            "$firecat.power = 7;",
            "$firecat.toughness = 1;",
        ],
    );
    for mana in ["red: 4", "green: 5"] {
        run(
            compiler,
            &actions(&FIRECAT.replace("red: 5", mana), up),
            false,
        );
    }
    let instant_up = definitions(
        FIRECAT,
        r#"card @instant { name = "Generic Pending Instant"; types = [instant]; oracle_text = "You gain 1 life."; }"#,
    );
    facts(
        compiler,
        &actions(
            &instant_up,
            "A activate $firecat ability printed 3; A pass priority; B cast @instant as $spell hold; B pass priority; A activate $firecat ability printed 3 hold;",
        ),
        &[
            "$firecat.face_down = false;",
            "$firecat.power = 7;",
            "stack.objects = [$spell];",
        ],
    );
    let face_down_end = FIRECAT.replace("phase = precombat_main", "phase = postcombat_main");
    facts(
        compiler,
        &actions(
            &face_down_end,
            "A activate $firecat ability printed 3; A pass priority; B pass priority;",
        ),
        &[
            "$firecat.zone = battlefield;",
            "$firecat.face_down = true;",
            "stack.objects = [];",
        ],
    );
    for (source, alias) in [
        (FIRECAT, "firecat"),
        (PUTREFAX, "putrefax"),
        (TROOPER, "trooper"),
    ] {
        let source = source
            .replace("active = A", "active = B")
            .replace("phase = precombat_main", "phase = postcombat_main")
            .replace("upcoming = [B, A]", "upcoming = [A, B]")
            .replace(
                "holder = A; started_with = A",
                "holder = B; started_with = B",
            )
            .replace("zone = hand;", "zone = battlefield;");
        facts(
            compiler,
            &actions(
                &source,
                "B pass priority; A pass priority; B pass priority; A pass priority;",
            ),
            &[
                &format!("${alias}.zone = A.graveyard;"),
                "$blocker.zone = battlefield;",
            ],
        );
    }
}

fn token_activation(compiler: &CasePackCompiler) {
    for mana in ["red: 0", "green: 1"] {
        run(
            compiler,
            &actions(
                &RAKKA.replace("red: 1", mana),
                "A activate $rakka ability printed 2;",
            ),
            false,
        );
    }
    run(
        compiler,
        &actions(
            &RAKKA.replace("red: 1", "red: 2"),
            "A activate $rakka ability printed 2; A activate $rakka ability printed 2;",
        ),
        false,
    );
    let source = definitions(
        &RAKKA.replace("red: 1", "red: 2"),
        r#"card @untap { name = "Generic Untap Spell"; types = [instant]; oracle_text = "Untap target creature."; }"#,
    );
    facts(
        compiler,
        &actions(
            &source,
            "A activate $rakka ability printed 2 creating $first; A cast @untap as $untap targeting $rakka; A activate $rakka ability printed 2 creating $second; A attack [$first, $second] at B;",
        ),
        &[
            "B.life = 14;",
            "$first.power = 3;",
            "$second.power = 3;",
            "$first.controller = A;",
            "$second.controller = A;",
            "$rakka.tapped = true;",
        ],
    );
}

fn hydra_protection(compiler: &CasePackCompiler) {
    let source = HYDRA
        .replace(
            "green: 4, blue: 3, colorless: 2",
            "green: 4, blue: 3, red: 1, colorless: 2",
        )
        .replace("mana B = { blue: 2 };", "mana B = { blue: 2, red: 1 };");
    let cast = "A cast $hydra choosing { variable x = 3; };";
    for actor in ["A", "B"] {
        let prefix = if actor == "B" { "A pass priority;" } else { "" };
        // Unsummon is blue. Lightning Bolt supplies the legal red target control.
        for (spell, legal) in [
            ("837182db-1bf3-4a2c-bd01-1af9d9873561", false),
            ("4457ed35-7c10-48c8-9776-456485fdf070", true),
        ] {
            let attempt = format!(
                "{cast} {prefix} {actor} cast oracle \"{spell}\" as $spell targeting $hydra;"
            );
            run(compiler, &actions(&source, &attempt), legal);
        }
    }
    let blocker = HYDRA.replace(
        "as $witness { owner = A; controller = A;",
        "as $witness { owner = B; controller = B;",
    );
    let block = format!("{cast} A attack [$hydra] at B hold; B block [$witness -> $hydra];");
    run(compiler, &actions(&blocker, &block), false);
    run(
        compiler,
        &actions(
            &blocker.replace(
                "c181d2a4-5959-4409-9bd3-ecedf8ec9516",
                "342199e0-15b6-4824-83da-25caef2592b3",
            ),
            &block,
        ),
        true,
    );
    facts(
        compiler,
        &actions(HYDRA, "A cast $hydra choosing { variable x = 0; };"),
        &["$hydra.zone = A.graveyard;"],
    );
}

fn damage_and_prowess(compiler: &CasePackCompiler) {
    facts(
        compiler,
        &actions(RAM, "A cast $ram; A attack [$ram] at B;"),
        &["B.life = 17;", "$ram.zone = battlefield;"],
    );
    let blocked = PUTREFAX.replace(
        "card \"Crimson Kobolds\" as $blocker {",
        "card \"Crimson Kobolds\" as $blocker { counters = {\"+0/+1\": 6};",
    );
    facts(
        compiler,
        &actions(
            &blocked,
            "A cast $putrefax; A attack [$putrefax] at B hold; B block [$blocker -> $putrefax];",
        ),
        &[
            "$blocker.counter[\"-1/-1\"] = 5;",
            "$blocker.damage = 0;",
            "$blocker.toughness = 2;",
            "B.life = 20;",
        ],
    );
    facts(
        compiler,
        &actions(
            SWIFTSPEAR,
            "A cast $swiftspear; A cast \"Urza's Bauble\" as $first; A cast \"Urza's Bauble\" as $second; A cast $creature_spell;",
        ),
        &["$swiftspear.power = 3;", "$swiftspear.toughness = 4;"],
    );
    let opponent_spell = SWIFTSPEAR.replace("state {", "state { mana B = { green: 1 };");
    facts(
        compiler,
        &actions(
            &opponent_spell,
            "A cast $swiftspear; A pass priority; B cast \"Mending Touch\" as $instant targeting $swiftspear;",
        ),
        &["$swiftspear.power = 1;", "$swiftspear.toughness = 2;"],
    );
}

#[test]
fn furnace_strider_haste_scope_original_replays_through_both_paths() {
    let compiler =
        CasePackCompiler::for_named_cards(&["Furnace Strider", "Balduvian Bears", "Forest"])
            .unwrap();
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("testdata/furnace-strider-haste-original.mtg"),
        include_str!("testdata/furnace-strider-haste-original.check"),
    );
}

#[test]
fn headcleaver_menace_block_exclusion_original_replays_through_both_paths() {
    let compiler =
        CasePackCompiler::for_named_cards(&["Sheoldred's Headcleaver", "Swamp"]).unwrap();
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("testdata/sheoldred-headcleaver-block-original.mtg"),
        include_str!("testdata/sheoldred-headcleaver-block-original.check"),
    );
}

#[test]
fn press_into_service_haste_scope_original_replays_through_both_paths() {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Press into Service",
        "Armored Warhorse",
        "Urza's Bauble",
    ])
    .unwrap();
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("testdata/press-into-service-haste-original.mtg"),
        include_str!("testdata/press-into-service-haste-original.check"),
    );
}
