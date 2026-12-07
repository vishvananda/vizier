//! Recipient review: these cards compose the existing static-selector, keyword,
//! level-band, counter, activation, hybrid-mana and combat owners. Rendering is
//! repaired in `vizier-content-magic::rules_text::static_render`; no IR shape changes.
//! Positive set cases pair with the selected flying, trample, haste, flash,
//! subtype, hexproof and leveler foundations in the support shards. These native
//! tests cover initial bands, resolutions, departure and targeting refusals.
//! `PlayerView` admission remains unverified on this worker base.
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
const CAPTAIN: &str = include_str!("testdata/drogskol-captain-lord-original.mtg");
const COMMANDER: &str = source!("ROE/coralhelm-commander");
const CHIEFTAIN: &str = source!("M10/goblin-chieftain");
const THISTLE: &str = source!("SHM/thistledown-liege");
const GLEN: &str = source!("SHM/glen-elendra-liege");
const BOAR: &str = source!("SHM/boartusk-liege");
const GEIST: &str = source!("ISD/battleground-geist");
const WARDEN: &str = source!("ISD/gallows-warden");

fn run(source: &str, legal: bool) -> ExecutedFixture {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Drogskol Captain",
            "Coralhelm Commander",
            "Goblin Chieftain",
            "Thistledown Liege",
            "Glen Elendra Liege",
            "Boartusk Liege",
            "Battleground Geist",
            "Gallows Warden",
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

pub(crate) fn catalog_lords_apply_keywords_only_to_the_selected_objects() {
    for (source, name) in [
        (GEIST, "Flying"),
        (WARDEN, "Flying"),
        (GLEN, "Flying"),
        (BOAR, "Trample"),
    ] {
        let result = run(source, true);
        keyword(&result, "subject", name, true);
    }
    let captain = run(CAPTAIN, false);
    keyword(&captain, "subject", "Flying", true);
    let prefix = CAPTAIN.replace("  B cast @ping as $enemy targeting $ally;", "");
    let positive = run(&prefix, true);
    stats(&positive, "subject", (2, 2));
    stats(&positive, "ally", (2, 4));
    stats(&positive, "soldier", (1, 3));
    stats(&positive, "opponent_spirit", (1, 3));
    for (alias, expected) in [
        ("subject", false),
        ("ally", true),
        ("soldier", false),
        ("opponent_spirit", false),
    ] {
        keyword(&captain, alias, "Hexproof", expected);
    }
    let chieftain = run(CHIEFTAIN, true);
    for (alias, expected) in [
        ("subject", true),
        ("goblin", true),
        ("human", false),
        ("opponent_goblin", false),
    ] {
        keyword(&chieftain, alias, "Haste", expected);
    }
    let thistle = run(THISTLE, true);
    keyword(&thistle, "subject", "Flash", true);
    for (source, blocker) in [
        (GEIST, "opponent_spirit"),
        (WARDEN, "opponent_spirit"),
        (GLEN, "opponent_blue"),
        (CAPTAIN, "opponent_spirit"),
    ] {
        let source = source.replace("active = B", "active = A");
        let source = actions(
            &source,
            &format!("A attack [$subject] at B hold; B block [${blocker} -> $subject];"),
        );
        let source = source.replace(
            "zone = battlefield; }",
            "zone = battlefield; controlled_since = before_current_turn; }",
        );
        run(&source, false);
    }
}

pub(crate) fn captain_targeting_tracks_controller_other_instances_and_departure() {
    let source = CAPTAIN.replace("definitions {", r#"definitions {
      card @pinger { name = "Generic Targeting Artifact"; types = [artifact]; abilities { activated deal_damage target 1 { mana_cost = []; taps_source = true; } } }
      card @remove { name = "Generic Creature Destruction"; types = [instant]; abilities { spell destroy_target card_type creature; } }
    "#).replace("state {", "state { card @pinger as $pinger { owner = B; controller = B; zone = battlefield; }")
        .replace("priority { holder = A; started_with = B; passed = [B]; }", "priority { holder = B; started_with = B; passed = []; }")
        .replace("as $ally { owner = A;", "as $ally { owner = B;");
    for alias in ["subject", "soldier", "opponent_spirit"] {
        run(
            &actions(
                &source,
                &format!("B cast @ping as $ping targeting ${alias};"),
            ),
            true,
        );
    }
    run(
        &actions(&source, "B cast @ping as $ping targeting $ally;"),
        false,
    );
    run(
        &actions(
            &source,
            "B activate $pinger ability printed 1 targeting $ally;",
        ),
        false,
    );
    let source = source.replace(
        "priority { holder = B; started_with = B; passed = []; }",
        "priority { holder = A; started_with = B; passed = [B]; }",
    );
    let departed = run(
        &actions(
            &source,
            "A cast @remove as $removal targeting $subject; B cast @ping as $ping targeting $ally;",
        ),
        true,
    );
    stats(&departed, "ally", (1, 3));
    keyword(&departed, "ally", "Hexproof", false);
    let doubled = source.replace("state {", "state { card \"Drogskol Captain\" as $second { owner = A; controller = A; zone = battlefield; }");
    let result = run(&actions(&doubled, "A pass priority;"), true);
    for alias in ["subject", "second"] {
        stats(&result, alias, (3, 3));
        keyword(&result, alias, "Hexproof", true);
    }
    stats(&result, "ally", (3, 5));
    run(
        &actions(
            &doubled,
            "A pass priority; B cast @ping as $ping targeting $subject;",
        ),
        false,
    );
}

pub(crate) fn commander_bands_and_paid_level_up_enforce_sorcery_timing() {
    let header = COMMANDER
        .split("definitions {")
        .next()
        .unwrap()
        .split("state {")
        .next()
        .unwrap();
    for (level, expected, flying, ally) in [
        (0, (2, 2), false, (1, 1)),
        (1, (2, 2), false, (1, 1)),
        (2, (3, 3), true, (1, 1)),
        (3, (3, 3), true, (1, 1)),
        (4, (4, 4), true, (2, 2)),
        (9, (4, 4), true, (2, 2)),
    ] {
        let source = format!(
            r#"{header}
definitions {{ card @merfolk {{ name = "Generic Merfolk"; types = [creature]; subtypes = [merfolk]; power = 1; toughness = 1; }} }}
state {{
  mana A = {{ colorless: 4 }};
  card "Coralhelm Commander" as $subject {{ owner = A; controller = A; zone = battlefield; counters = {{"level": {level}}}; }}
  card @merfolk as $ally {{ owner = A; controller = A; zone = battlefield; }}
}}
actions {{ A pass priority; }}"#
        );
        let source = if level == 0 {
            source.replace("counters = {\"level\": 0};", "")
        } else {
            source
        };
        let initial = run(&source, true);
        stats(&initial, "subject", expected);
        stats(&initial, "ally", ally);
        keyword(&initial, "subject", "Flying", flying);
        if level == 0 {
            let leveled = run(
                &actions(
                    &source,
                    "A activate $subject ability printed 1; A activate $subject ability printed 1; A activate $subject ability printed 1; A activate $subject ability printed 1;",
                ),
                true,
            );
            stats(&leveled, "subject", (4, 4));
            stats(&leveled, "ally", (2, 2));
            keyword(&leveled, "subject", "Flying", true);
        }
    }
    for source in [
        COMMANDER.replace(
            "phase = precombat_main; step = none",
            "phase = ending; step = end",
        ),
        COMMANDER.replace("active = A", "active = B").replace(
            "state {",
            "state { priority { holder = A; started_with = B; passed = [B]; }",
        ),
    ] {
        run(
            &actions(&source, "A activate $subject ability printed 1;"),
            false,
        );
    }
    let unpaid = COMMANDER.replace("mana A = { colorless: 2 };", "");
    run(
        &actions(&unpaid, "A activate $subject ability printed 1;"),
        false,
    );
}
