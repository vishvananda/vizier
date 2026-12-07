//! Review counterexamples use the catalog Oracle programs, including both split faces.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use std::collections::BTreeMap;
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

macro_rules! case {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}
const STATUS: &str = case!("GRN/status-statue");
const BOROS: &str = include_str!("testdata/sets-RAV-boros-guildmage-mutation.mtg");
const GOLGARI: &str = case!("RAV/golgari-guildmage");
const MORSEL: &str = case!("SHM/morselhoarder");
const CINDER: &str = case!("SHM/cultbrand-cinder");
const NECTARS: &str = case!("SHM/oracle-of-nectars");
const MINISTER: &str = case!("DIS/minister-of-impediments");
const JAVELIN: &str = include_str!("testdata/flame-javelin-probe.mtg");

struct Harness {
    compiler: CasePackCompiler,
    packs: BTreeMap<crate::content::FixturePackKey, vizier_magic::CardPack>,
}
impl Harness {
    fn new() -> Self {
        static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
        Self {
            compiler: COMPILER
                .get_or_init(|| {
                    CasePackCompiler::for_named_cards(&[
                        "Status // Statue",
                        "Dutiful Servants",
                        "Ferocious Zheng",
                        "Urza's Bauble",
                        "Grizzly Bears",
                        "Fervor",
                        "Boros Guildmage",
                        "Golgari Guildmage",
                        "Morselhoarder",
                        "Cultbrand Cinder",
                        "Oracle of Nectars",
                        "Minister of Impediments",
                        "Flame Javelin",
                        "Savage Knuckleblade",
                        "Plains",
                        "Island",
                        "Swamp",
                        "Mountain",
                        "Forest",
                    ])
                    .unwrap()
                })
                .clone(),
            packs: BTreeMap::new(),
        }
    }

    fn run(&mut self, source: &str, legal: bool) -> ExecutedFixture {
        let parsed = parse_input(source, "hybrid-packet.mtg").unwrap();
        let pack = self
            .packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| self.compiler.compile_fixture(&parsed).unwrap())
            .clone();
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
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{source}\n{:?}",
            result.report
        );
        let prior = result.report.outcomes.len() - 1;
        assert!(
            result.report.outcomes[..prior]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    ActionResult::Committed | ActionResult::Suspended
                )),
            "{:?}",
            result.report
        );
        assert_eq!(
            result.report.outcomes[prior].result(),
            if legal {
                ActionResult::Committed
            } else {
                ActionResult::Rejected
            }
        );
        if legal {
            assert!(result.report.replay_checked);
        }
        result
    }
}

fn actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{ {actions} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn characteristics(
    result: &ExecutedFixture,
    alias: &str,
) -> vizier_magic::state::CurrentCharacteristics {
    let aliases = crate::observe::live_aliases(&result.fixture.engine, &result.lineages);
    result
        .fixture
        .engine
        .current_characteristics(aliases[alias])
        .unwrap()
}

fn keyword(result: &ExecutedFixture, alias: &str, name: &str, present: bool) {
    let id = result
        .fixture
        .engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for(name)
        .unwrap();
    assert_eq!(
        characteristics(result, alias).keywords.contains(&id),
        present,
        "{alias}: {name}"
    );
}

fn stats(result: &ExecutedFixture, alias: &str, power: i64, toughness: i64) {
    let current = characteristics(result, alias);
    assert_eq!(current.power.map(vizier_core::CheckedI64::get), Some(power));
    assert_eq!(
        current.toughness.map(vizier_core::CheckedI64::get),
        Some(toughness)
    );
}

fn ending(source: &str) -> String {
    let turn =
        "turn { number = 2; active = A; phase = precombat_main; step = none; upcoming = [B, A]; }";
    source
        .replace(
            turn,
            "turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }",
        )
        .replace(
            "state {",
            "state { priority { holder = A; started_with = A; passed = []; }",
        )
}

pub(crate) fn status_faces_enforce_targets_costs_and_expiration() {
    let mut run = Harness::new();
    let result = run.run(STATUS, true);
    stats(&result, "creature", 2, 5);
    keyword(&result, "creature", "Deathtouch", false);
    let buff =
        "A cast $status choosing { mode_group 1 = [mode 1]; target_group 1 = [$creature]; };";
    for mana in ["green: 1", "black: 1"] {
        let source = STATUS.replace("black: 4, green: 4, colorless: 6", mana);
        let result = run.run(&actions(&source, buff), true);
        stats(&result, "creature", 3, 6);
        keyword(&result, "creature", "Deathtouch", true);
    }
    run.run(
        &actions(STATUS, &buff.replace("$creature", "$artifact")),
        false,
    );
    let source = ending(STATUS);
    let result = run.run(
        &actions(
            &source,
            &format!("{buff} A pass priority; B pass priority;"),
        ),
        true,
    );
    stats(&result, "creature", 2, 5);
    keyword(&result, "creature", "Deathtouch", false);
    let destroy = "A cast $statue_artifact choosing { mode_group 1 = [mode 2]; target_group 1 = [$artifact]; };";
    let full = STATUS.replace(
        "black: 4, green: 4, colorless: 6",
        "black: 1, green: 1, colorless: 2",
    );
    run.run(&actions(&full, destroy), true);
    run.run(
        &actions(&full.replace("colorless: 2", "colorless: 1"), destroy),
        false,
    );
    let land = STATUS.replace(
        "state {",
        "state { card oracle \"a3fb7228-e76b-4e96-a40e-20b5fed75685\" as $land { owner = B; controller = B; zone = battlefield; }",
    );
    run.run(
        &actions(&land, &destroy.replace("$artifact", "$land")),
        false,
    );
    run.run(
        &actions(STATUS, &destroy.replace("[$artifact]", "[B]")),
        false,
    );
}

pub(crate) fn boros_grants_enable_fresh_attack_and_expire_at_cleanup() {
    let mut run = Harness::new();
    let result = run.run(BOROS, true);
    keyword(&result, "haste_target", "Haste", false);
    keyword(&result, "strike_target", "First strike", false);
    run.run(&actions(BOROS,
        "A cast $haste_target; A activate $mage ability printed 2 targeting $strike_target; A attack [$haste_target, $strike_target] at B hold;"), false);
    let grants = "A activate $mage ability printed 1 targeting $haste_target; A activate $mage ability printed 2 targeting $strike_target;";
    let end = ending(BOROS).replace(
        "as $haste_target { owner = A; zone = A.hand; }",
        "as $haste_target { owner = A; controller = A; zone = battlefield; }",
    );
    let result = run.run(&actions(&end, grants), true);
    keyword(&result, "haste_target", "Haste", true);
    keyword(&result, "strike_target", "First strike", true);
    let result = run.run(
        &actions(&end, &format!("{grants} A pass priority; B pass priority;")),
        true,
    );
    keyword(&result, "haste_target", "Haste", false);
    keyword(&result, "strike_target", "First strike", false);
    let creature = "card \"Memnite\" as $haste_target";
    assert!(end.contains(creature));
    let noncreature = end.replace(creature, "card \"Urza's Bauble\" as $haste_target");
    run.run(
        &actions(
            &noncreature,
            "A activate $mage ability printed 1 targeting $haste_target;",
        ),
        false,
    );
    run.run(
        &actions(
            &end.replace("red: 1, white: 1, colorless: 2", "colorless: 2"),
            "A activate $mage ability printed 1 targeting $haste_target;",
        ),
        false,
    );
}

pub(crate) fn morselhoarder_entry_and_each_color_require_one_counter_per_activation() {
    use vizier_magic::state::ManaKind;
    let mut run = Harness::new();
    let entered = run.run(&actions(MORSEL, "A cast $morselhoarder;"), true);
    stats(&entered, "morselhoarder", 4, 2);
    for (color, kind) in [
        ("white", ManaKind::White),
        ("blue", ManaKind::Blue),
        ("black", ManaKind::Black),
        ("red", ManaKind::Red),
        ("green", ManaKind::Green),
    ] {
        let source = actions(
            MORSEL,
            &format!(
                "A cast $morselhoarder; A activate $morselhoarder ability printed 2 producing {color};"
            ),
        );
        let result = run.run(&source, true);
        stats(&result, "morselhoarder", 5, 3);
        let player = result.fixture.players["A"];
        assert!(
            result.fixture.engine.state().active_instance().players[&player]
                .mana
                .iter()
                .any(|unit| unit.kind == kind),
            "{color}"
        );
    }
    let third = MORSEL.trim_end().strip_suffix('}').unwrap().to_owned()
        + " A activate $morselhoarder ability printed 2 producing green; }";
    let result = run.run(&third, false);
    stats(&result, "morselhoarder", 6, 4);
    run.run(&actions(MORSEL, "A cast $morselhoarder; A activate $morselhoarder ability printed 2 producing colorless;"), false);
}

pub(crate) fn golgari_return_requires_own_graveyard_creature_and_legal_sacrifice() {
    let mut run = Harness::new();
    run.run(GOLGARI, true);
    let activate = "A activate $recursion ability printed 1 targeting $grave_target choosing { sacrifice = $sacrifice; };";
    let foreign = GOLGARI.replace(
        "as $grave_target { owner = A; controller = A;",
        "as $grave_target { owner = B; controller = B;",
    );
    run.run(&actions(&foreign, activate), false);
    let noncreature = GOLGARI.replace(
        "card \"Leopard-Spotted Jiao\" as $grave_target",
        "card \"Urza's Bauble\" as $grave_target",
    );
    assert_ne!(noncreature, GOLGARI);
    run.run(&actions(&noncreature, activate), false);
    run.run(
        &actions(
            GOLGARI,
            &activate.replace("targeting $grave_target", "targeting $sacrifice"),
        ),
        false,
    );
    let foreign_cost = GOLGARI.replace(
        "as $sacrifice { owner = A; controller = A;",
        "as $sacrifice { owner = B; controller = B;",
    );
    run.run(&actions(&foreign_cost, activate), false);
    let no_black = GOLGARI.replace(
        "black: 2, green: 2, colorless: 16",
        "green: 2, colorless: 16",
    );
    run.run(&actions(&no_black, activate), false);
    let opponent = GOLGARI.replace(
        "as $counter_target { owner = A; controller = A;",
        "as $counter_target { owner = B; controller = B;",
    );
    run.run(&actions(&opponent, "A activate $countermage ability printed 2 targeting $counter_target; A activate $countermage ability printed 2 targeting $counter_target;"), true);
}

pub(crate) fn minister_hybrid_cost_tap_payment_and_creature_domain() {
    let mut run = Harness::new();
    let hand = MINISTER.replace("as $minister { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }", "as $minister { owner = A; zone = A.hand; }");
    for color in ["white", "blue"] {
        let source = hand.replace(
            "state {",
            &format!("state {{ mana A = {{ colorless: 2, {color}: 1 }};"),
        );
        run.run(&actions(&source, "A cast $minister;"), true);
        run.run(
            &actions(
                &source,
                "A cast $minister; A activate $minister ability printed 1 targeting $target;",
            ),
            false,
        );
    }
    run.run(&actions(MINISTER, "A activate $minister ability printed 1 targeting $target; A activate $minister ability printed 1 targeting $target;"), false);
    run.run(
        &actions(
            MINISTER,
            "A activate $minister ability printed 1 targeting $minister;",
        ),
        true,
    );
    let tapped_target = MINISTER.replace(
        "as $target { owner = B; controller = B; zone = battlefield; }",
        "as $target { owner = B; controller = B; zone = battlefield; tapped = true; }",
    );
    run.run(&tapped_target, true);
    let land = MINISTER.replace(
        "state {",
        "state { card \"Mountain\" as $land { owner = B; controller = B; zone = battlefield; }",
    );
    run.run(
        &actions(
            &land,
            "A activate $minister ability printed 1 targeting $land;",
        ),
        false,
    );
}

pub(crate) fn nectars_x_zero_and_nonzero_pay_exactly_and_require_tap() {
    let mut run = Harness::new();
    let activate = "A activate $oracle ability printed 1 choosing { variable x = 2; };";
    run.run(NECTARS, true);
    run.run(
        &actions(&NECTARS.replace("green: 2", "green: 1"), activate),
        false,
    );
    run.run(
        &actions(
            NECTARS,
            &format!(
                "{activate} A activate $oracle ability printed 1 choosing {{ variable x = 0; }};"
            ),
        ),
        false,
    );
    let fresh = NECTARS.replace("as $oracle { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }", "as $oracle { owner = A; zone = A.hand; }")
        .replace("green: 2", "green: 5");
    run.run(
        &actions(&fresh, &format!("A cast $oracle; {activate}")),
        false,
    );
}

pub(crate) fn flame_javelin_all_payment_branches_keep_four_damage_and_mana_value_six() {
    let mut run = Harness::new();
    for (mana, legal) in [
        ("red: 3", true),
        ("colorless: 6", true),
        ("red: 1, colorless: 4", true),
        ("red: 2, colorless: 2", true),
        ("red: 2", false),
        ("colorless: 5", false),
        ("red: 1, colorless: 3", false),
    ] {
        let source = JAVELIN.replace("red: 4, colorless: 10", mana);
        let result = run.run(&actions(&source, "A cast $javelin targeting B;"), legal);
        if legal {
            let parsed = parse_input(
                &actions(&source, "A cast $javelin targeting B;"),
                "javelin.mtg",
            )
            .unwrap();
            let pack = run.compiler.compile_fixture(&parsed).unwrap();
            let input = elaborate_input(parsed, &pack).unwrap();
            let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
            assert!(output.contains("B.life = 16;"), "{output}");
        }
    }
    let creature = "card @creature as $creature";
    assert!(JAVELIN.contains(creature));
    let artifact = JAVELIN.replace(creature, "card \"Urza's Bauble\" as $creature");
    run.run(
        &actions(&artifact, "A cast $javelin targeting $creature;"),
        false,
    );
    let parsed = parse_input(JAVELIN, "javelin.mtg").unwrap();
    let pack = run.compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let object = fixture
        .engine
        .state()
        .objects()
        .get(fixture.objects["javelin"])
        .unwrap();
    let face = object.representation.card_like().unwrap().face.face;
    assert_eq!(
        fixture
            .engine
            .card_pack()
            .mana_value(face, &BTreeMap::new())
            .unwrap()
            .get(),
        6
    );
}

fn cinder_with_noncreature_target() -> String {
    let target = "card \"Bonebreaker Giant\" as $target";
    assert!(CINDER.contains(target));
    CINDER.replace(target, "card \"Urza's Bauble\" as $target")
}

pub(crate) fn cultbrand_entry_target_is_mandatory_and_accepts_any_creature() {
    let mut run = Harness::new();
    run.run(CINDER, true);
    run.run(
        &actions(
            &cinder_with_noncreature_target(),
            "A cast $cinder; A choose for $cinder choice 0 = $target;",
        ),
        false,
    );
    let own = CINDER.replace(
        "as $target { owner = B; controller = B;",
        "as $target { owner = A; controller = A;",
    );
    run.run(&actions(&own, "A cast $cinder; A choose for $cinder choice 0 = $target; A pass priority; B pass priority;"), true);
}

pub(crate) fn canonical_hybrid_cases_match_expectations_through_both_recipients() {
    macro_rules! pair {
        ($path:literal) => {
            (
                case!($path).as_bytes(),
                include_str!(concat!("../../../compliance/cases/sets/", $path, ".check")),
            )
        };
    }
    let pairs = [
        pair!("GRN/status-statue"),
        pair!("RAV/boros-guildmage"),
        pair!("RAV/golgari-guildmage"),
        pair!("SHM/morselhoarder"),
        pair!("SHM/cultbrand-cinder"),
        pair!("SHM/oracle-of-nectars"),
        pair!("DIS/minister-of-impediments"),
        pair!("SHM/flame-javelin"),
    ];
    let sources = pairs.iter().map(|(source, _)| *source).collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (source, expected) in pairs {
        let native = run(source, "hybrid-packet.mtg", ExecutionPath::Native);
        assert_eq!(
            native.code,
            0,
            "{}",
            String::from_utf8_lossy(&native.output)
        );
        let recipient = run(source, "hybrid-packet.mtg", ExecutionPath::PlayerView);
        assert_eq!(
            recipient.code,
            0,
            "{}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(native.output, recipient.output);
        let output = String::from_utf8(native.output).unwrap();
        for fact in expected
            .lines()
            .filter(|line| *line != "legal;" && !line.is_empty())
        {
            let satisfied = if let Some(key) = fact.strip_suffix(" = absent;") {
                // Zero counters are omitted from a plain state observation.
                !output.lines().any(|line| {
                    line.split_once(" = ")
                        .is_some_and(|(name, value)| name == key && value != "absent;")
                })
            } else {
                output.lines().any(|line| line == fact)
            };
            assert!(satisfied, "expected {fact}: {output}");
        }
    }
}

pub(crate) fn hybrid_restrictions_reject_through_recipient_payment_and_action_handles() {
    let depleted = MORSEL.trim_end().strip_suffix('}').unwrap().to_owned()
        + " A activate $morselhoarder ability printed 2 producing green; }";
    let noncreature = cinder_with_noncreature_target();
    let foreign = GOLGARI.replace(
        "as $grave_target { owner = A; controller = A;",
        "as $grave_target { owner = B; controller = B;",
    );
    let cases = [
        actions(
            STATUS,
            "A cast $status choosing { mode_group 1 = [mode 1]; target_group 1 = [$artifact]; };",
        ),
        actions(
            BOROS,
            "A cast $haste_target; A attack [$haste_target] at B hold;",
        ),
        depleted,
        actions(
            &noncreature,
            "A cast $cinder; A choose for $cinder choice 0 = $target;",
        ),
        actions(
            &foreign,
            "A activate $recursion ability printed 1 targeting $grave_target choosing { sacrifice = $sacrifice; };",
        ),
        actions(
            MINISTER,
            "A activate $minister ability printed 1 targeting $target; A activate $minister ability printed 1 targeting $target;",
        ),
        actions(
            &NECTARS.replace("green: 2", "green: 1"),
            "A activate $oracle ability printed 1 choosing { variable x = 2; };",
        ),
        actions(
            &JAVELIN.replace("red: 4, colorless: 10", "colorless: 5"),
            "A cast $javelin targeting B;",
        ),
    ];
    let sources = cases.iter().map(String::as_bytes).collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for source in cases {
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = run(source.as_bytes(), "hybrid-restriction.mtg", path);
            assert_eq!(
                result.code,
                1,
                "{path:?}: {}",
                String::from_utf8_lossy(&result.output)
            );
        }
    }
}
