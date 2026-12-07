//! These eight set cases compose the existing static selector/keyword, modal,
//! targeting, damage, zone-return and cleanup owners without changing their IR.
//! Counterexamples below check initial characteristics, attack state, targeting
//! decisions, resolution and source departure. Positive cases are the assigned
//! SHM mentors, MRD Abunas, DST Forge, DTK Onslaught and MIR/PLS charms; negative
//! variations retain those IDs and are executed here with outcome checks.
//! Native evidence only; unified `PlayerView` admission remains unverified.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

macro_rules! source {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}
const BLOOD: &str = source!("SHM/bloodmark-mentor");
const ROUGH: &str = source!("SHM/roughshod-mentor");
const CORROSIVE: &str = source!("SHM/corrosive-mentor");
const ABUNAS: &str = include_str!("testdata/leonin-abunas-original.mtg");
const FORGE: &str = source!("DST/darksteel-forge");
const ONSLAUGHT: &str = source!("DTK/berserkers-onslaught");
const CHAOS: &str = source!("MIR/chaos-charm");
const DARIGAAZ: &str = source!("PLS/darigaaz-s-charm");

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

struct ReviewResult {
    executed: ExecutedFixture,
    observation: String,
}

fn run(source: &str, legal: bool) -> ReviewResult {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Bloodmark Mentor",
            "Roughshod Mentor",
            "Corrosive Mentor",
            "Leonin Abunas",
            "Darksteel Forge",
            "Berserkers' Onslaught",
            "Chaos Charm",
            "Darigaaz's Charm",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "mentor-charm-review.mtg").unwrap();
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
    let observation = if legal {
        serialize_observation(&observe(&result, &input).unwrap()).unwrap()
    } else {
        String::new()
    };
    ReviewResult {
        executed: result,
        observation,
    }
}

fn keyword(result: &ReviewResult, alias: &str, name: &str, expected: bool) {
    let engine = &result.executed.fixture.engine;
    let id = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for(name)
        .unwrap();
    let current = engine
        .current_characteristics(result.executed.fixture.objects[alias])
        .unwrap();
    assert_eq!(current.keywords.contains(&id), expected, "{alias}: {name}");
}

fn facts(result: &ReviewResult, expected: &[&str]) {
    let output = &result.observation;
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

pub(crate) fn mentors_select_color_creature_and_controller_and_include_themselves() {
    for (source, name, creature, artifact, word) in [
        (
            BLOOD,
            "Bloodmark Mentor",
            "Goblin Electromancer",
            "Dueling Rapier",
            "First strike",
        ),
        (
            ROUGH,
            "Roughshod Mentor",
            "Korlessa, Scale Singer",
            "Ranger's Longbow",
            "Trample",
        ),
        (
            CORROSIVE,
            "Corrosive Mentor",
            "Vodalian Zombie",
            "Onyx Goblet",
            "Wither",
        ),
    ] {
        let (prefix, _) = source.split_once("state {").unwrap();
        let header = prefix
            .split_once("definitions {")
            .map_or(prefix, |(header, _)| header);
        let source = format!(
            r#"{header}
        state {{
          mana A = {{ black: 2, colorless: 1 }};
          card "{name}" as $mentor {{ owner = A; controller = A; zone = battlefield; }}
          card "{creature}" as $ally {{ owner = B; controller = A; zone = battlefield; }}
          card "{creature}" as $enemy {{ owner = A; controller = B; zone = battlefield; }}
          card "Kozilek's Shrieker" as $wrong {{ owner = A; controller = A; zone = battlefield; }}
          card "{artifact}" as $artifact {{ owner = A; controller = A; zone = battlefield; }}
        }} actions {{ A pass priority; }}"#
        );
        let initial = run(&source, true);
        for (alias, expected) in [
            ("mentor", true),
            ("ally", true),
            ("enemy", false),
            ("wrong", false),
            ("artifact", false),
        ] {
            keyword(&initial, alias, word, expected);
        }
        let removed = run(
            &actions(&source, "A cast \"Murder\" as $remove targeting $mentor;"),
            true,
        );
        keyword(&removed, "ally", word, false);
    }
}

pub(crate) fn artifact_grants_include_noncreatures_and_follow_controller_and_departure() {
    let initial = run(&actions(ABUNAS, "A pass priority;"), true);
    keyword(&initial, "protected", "Hexproof", true);
    keyword(&initial, "unprotected", "Hexproof", false);
    keyword(&initial, "guardian", "Hexproof", false);
    // Friendly targeting succeeds before the opponent attempts the protected target.
    run(
        &actions(
            ABUNAS,
            "A cast @tap as $tap targeting $protected; A pass priority; B cast $second_spell targeting $protected;",
        ),
        false,
    );
    let ability = ABUNAS.replace("definitions {", r#"definitions {
      card @pinger { name = "Generic Artifact Tapper"; types = [artifact]; oracle_text = "{T}: Tap target artifact."; }
    "#).replace("state {", "state { card @pinger as $pinger { owner = B; controller = B; zone = battlefield; }");
    run(
        &actions(
            &ability,
            "A pass priority; B activate $pinger ability printed 1 targeting $protected;",
        ),
        false,
    );
    let prefix = run(
        &actions(
            ABUNAS,
            "A cast @tap as $tap targeting $protected; A pass priority; B cast $first_spell targeting $unprotected;",
        ),
        true,
    );
    facts(
        &prefix,
        &[
            "$protected.tapped = true;",
            "$unprotected.zone = A.graveyard;",
        ],
    );
    run(ABUNAS, true);

    let initial = run(&actions(FORGE, "A pass priority;"), true);
    for (alias, expected) in [
        ("forge", true),
        ("protected", true),
        ("protected_creature", true),
        ("opponent", false),
    ] {
        keyword(&initial, alias, "Indestructible", expected);
    }
    run(
        &actions(FORGE, "B cast $first_destroy targeting $forge;"),
        true,
    );
    // Exile the source: marked lethal damage now destroys its former beneficiary.
    let removal = FORGE.replace("red: 3, colorless: 3", "red: 3, colorless: 4, white: 1");
    let removed = run(
        &actions(
            &removal,
            "B cast $burn targeting $protected_creature; B cast \"Revoke Existence\" as $exile targeting $forge; B cast $first_destroy targeting $protected;",
        ),
        true,
    );
    facts(
        &removed,
        &[
            "$forge.zone = exile;",
            "$protected_creature.zone = A.graveyard;",
            "$protected.zone = A.graveyard;",
        ],
    );
}

pub(crate) fn onslaught_grants_only_while_attacking_under_its_controller() {
    let initial = run(&actions(ONSLAUGHT, "A pass priority;"), true);
    keyword(&initial, "red", "Double strike", false);
    let attacking = run(&actions(ONSLAUGHT, "A attack [$red] at B hold;"), true);
    keyword(&attacking, "red", "Double strike", true);
    keyword(&attacking, "white", "Double strike", false);
    let opposing = ONSLAUGHT.replace(
        "as $onslaught { owner = A; controller = A;",
        "as $onslaught { owner = B; controller = B;",
    );
    let attack = run(&opposing, true);
    facts(&attack, &["B.life = 15;"]);
    let borrowed = ONSLAUGHT.replace("as $red { owner = A;", "as $red { owner = B;");
    facts(&run(&borrowed, true), &["B.life = 10;"]);
    let blocking = ONSLAUGHT.replace(
        "as $white { owner = A; controller = A;",
        "as $white { owner = B; controller = B;",
    );
    let blocked = run(
        &actions(
            &blocking,
            "A attack [$red] at B hold; B block [$white -> $red];",
        ),
        true,
    );
    facts(
        &blocked,
        &["$white.zone = B.graveyard;", "$red.zone = battlefield;"],
    );
}

pub(crate) fn chaos_modes_restrict_targets_and_haste_expires() {
    for action in [
        "A cast $destroy_spell choosing { mode_group 1 = [mode 1]; target_group 1 = [$damage_target]; };",
        "A cast $damage_spell choosing { mode_group 1 = [mode 2]; target_group 1 = [B]; };",
        "A cast $haste_spell choosing { mode_group 1 = [mode 3]; target_group 1 = [B]; };",
        "A cast $haste_spell choosing { mode_group 1 = []; };",
        "A cast $haste_spell choosing { mode_group 1 = [mode 1, mode 2]; target_group 1 = [$wall]; target_group 2 = [$damage_target]; };",
    ] {
        run(&actions(CHAOS, action), false);
    }
    let prefix = CHAOS.split_once("  A attack").unwrap().0.to_owned() + "}";
    let granted = run(&prefix, true);
    keyword(&granted, "haste_target", "Haste", true);
    facts(
        &granted,
        &["$damage_target.damage = 1;", "$wall.zone = B.graveyard;"],
    );
    keyword(&run(CHAOS, true), "haste_target", "Haste", false);
    let enemy = run(
        &actions(
            CHAOS,
            "A cast $haste_spell choosing { mode_group 1 = [mode 3]; target_group 1 = [$damage_target]; };",
        ),
        true,
    );
    keyword(&enemy, "damage_target", "Haste", true);
}

pub(crate) fn darigaaz_modes_restrict_graveyard_and_type_and_pump_expires() {
    for source in [
        DARIGAAZ.replace(
            "owner = A; zone = A.graveyard;",
            "owner = B; zone = B.graveyard;",
        ),
        DARIGAAZ.replace(
            "card \"Dwarven Trader\" as $grave_creature",
            "card \"Urza's Bauble\" as $grave_creature",
        ),
        DARIGAAZ.replace(
            "owner = A; zone = A.graveyard;",
            "owner = A; zone = A.hand;",
        ),
    ] {
        run(
            &actions(
                &source,
                "A cast $return_spell choosing { mode_group 1 = [mode 1]; target_group 1 = [$grave_creature]; };",
            ),
            false,
        );
    }
    for action in [
        "A cast $pump_spell choosing { mode_group 1 = [mode 3]; target_group 1 = [B]; };",
        "A cast $pump_spell choosing { mode_group 1 = []; };",
        "A cast $pump_spell choosing { mode_group 1 = [mode 2, mode 3]; target_group 1 = [B]; target_group 2 = [$pump_target]; };",
    ] {
        run(&actions(DARIGAAZ, action), false);
    }
    let prefix = DARIGAAZ.split_once("  A attack").unwrap().0.to_owned() + "}";
    facts(
        &run(&prefix, true),
        &[
            "$pump_target.power = 5;",
            "$pump_target.toughness = 5;",
            "$damage_target.damage = 3;",
            "$walker.counter[\"loyalty\"] = 2;",
        ],
    );
    facts(
        &run(DARIGAAZ, true),
        &[
            "$pump_target.power = 2;",
            "$pump_target.toughness = 2;",
            "B.life = 12;",
        ],
    );
}

#[test]
fn two_mentor_instances_on_one_creature_agree_through_both_recipients() {
    let cases: [(&str, &[u8], &str); 2] = [
        (
            "mentor-multiple-instances",
            include_bytes!("testdata/mentor-multiple-instances.mtg"),
            include_str!("testdata/mentor-multiple-instances.check"),
        ),
        (
            "mentor-rechecks-after-counter",
            include_bytes!("testdata/mentor-rechecks-after-counter.mtg"),
            include_str!("testdata/mentor-rechecks-after-counter.check"),
        ),
    ];
    let sources = cases.map(|(_, source, _)| source);
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (name, source, expected) in cases {
        let native = execute(source, name, crate::ExecutionPath::Native);
        let recipient = execute(source, name, crate::ExecutionPath::PlayerView);
        let output = String::from_utf8_lossy(&native.output);
        assert_eq!(native.code, 0, "{name}: {output}");
        assert_eq!(recipient.code, 0, "{name}: {:?}", recipient.output);
        assert_eq!(native.output, recipient.output, "{name}");
        for fact in expected.lines().filter(|line| !line.is_empty()) {
            assert!(
                output.lines().any(|line| line == fact),
                "{name}: missing {fact}: {output}"
            );
        }
    }
}
