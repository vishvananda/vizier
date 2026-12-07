//! Exact Oracle cards compose the existing morph, attachment and combat owners.
//! Each counterexample checks its legal prefix before the intended rejection.
//! Recipient impact: these cards compose `compiler_megamorph`/`compiler_equip` and
//! the existing morph/attachment/combat owners without a new view shape. The
//! `PlayerView` path checks both recipients and wire round trips at casting,
//! turn-up, equip targeting/payment/resolution and combat boundaries. These
//! tests verify this checkout; unified integration admission remains unverified.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const NEMESIS: &str = include_str!("../../../compliance/cases/sets/DTK/dirgur-nemesis.mtg");
const AVEN: &str = include_str!("../../../compliance/cases/sets/DTK/aven-sunstriker.mtg");
const EQUIPMENT: [&str; 6] = [
    include_str!("testdata/fireshrieker-probe.mtg"),
    include_str!("testdata/hard-won-jitte-probe.mtg"),
    include_str!("../../../compliance/cases/sets/SOM/bladed-pinions.mtg"),
    include_str!("testdata/cloak-of-the-bat-probe.mtg"),
    include_str!("testdata/fleetfeather-sandals-probe.mtg"),
    include_str!("testdata/cobbled-wings-probe.mtg"),
];
const PATHS: [ExecutionPath; 2] = [ExecutionPath::Native, ExecutionPath::PlayerView];

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Dirgur Nemesis",
            "Aven Sunstriker",
            "Fireshrieker",
            "Hard-Won Jitte",
            "Bladed Pinions",
            "Cloak of the Bat",
            "Fleetfeather Sandals",
            "Cobbled Wings",
            "Balduvian Bears",
            "Giant Spider",
            "Island",
            "Mountain",
            "Forest",
            "Plains",
            "Swamp",
        ])
        .expect("canonical Oracle cards")
    })
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn pack(parsed: &proto::ComplianceInput) -> vizier_magic::CardPack {
    thread_local! {
        static PACKS: std::cell::RefCell<std::collections::BTreeMap<crate::content::FixturePackKey, vizier_magic::CardPack>> =
            const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
    }
    PACKS.with(|packs| {
        packs
            .borrow_mut()
            .entry(crate::CasePackCompiler::fixture_key(parsed))
            .or_insert_with(|| compiler().compile_fixture(parsed).unwrap())
            .clone()
    })
}

fn run(source: &str, count: usize, legal: bool, path: ExecutionPath) -> (ExecutedFixture, String) {
    let mut parsed = parse_input(source, "megamorph-equipment-packet.mtg").unwrap();
    parsed.actions.truncate(count);
    let pack = pack(&parsed);
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path)
        .unwrap_or_else(|error| panic!("{path:?}: {error:?}\n{source}"));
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
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    let preceding = input.actions.len() - usize::from(!legal);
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
    if legal {
        assert!(result.report.replay_checked);
    } else {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
    }
    let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
    (result, output)
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

fn keywords(result: &ExecutedFixture, alias: &str) -> Vec<String> {
    let engine = &result.fixture.engine;
    let object = crate::observe::live_aliases(engine, &result.lineages)[alias];
    let characteristics = engine.current_characteristics(object).unwrap();
    let registry = &engine.card_pack().catalog().registries.keywords;
    let mut names = characteristics
        .keywords
        .iter()
        .map(|id| registry.get(*id).unwrap().external_id.clone())
        .collect::<Vec<_>>();
    names.sort();
    names
}

fn reject(source: &str, count: usize, path: ExecutionPath) {
    let mut parsed = parse_input(source, "megamorph-equipment-negative.mtg").unwrap();
    parsed.actions.truncate(count);
    let count = parsed.actions.len();
    if count > 1 {
        run(source, count - 1, true, path);
    }
    let pack = pack(&parsed);
    let input = elaborate_input(parsed, &pack).unwrap();
    match execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path) {
        Ok(result) => {
            assert_eq!(
                result.report.category,
                CaseCategory::Illegal,
                "{:?}",
                result.report
            );
            assert_eq!(result.report.outcomes.len(), count);
            assert_eq!(
                result.report.outcomes.last().unwrap().result(),
                proto::ActionResult::Rejected
            );
        }
        Err(error) => {
            assert_eq!(path, ExecutionPath::PlayerView);
            assert_eq!(
                error.kind(),
                crate::ComplianceErrorKind::RecipientRejected,
                "{error:?}"
            );
        }
    }
}

pub(crate) fn megamorph_masks_keywords_and_restores_them_with_one_counter() {
    for path in PATHS {
        for (source, expected) in [
            (NEMESIS, vec!["Defender", "Megamorph"]),
            (AVEN, vec!["Double strike", "Flying", "Megamorph"]),
        ] {
            let (masked, output) = run(source, 2, true, path);
            facts(
                &output,
                &[
                    "$morph.face_down = true;",
                    "$morph.power = 2;",
                    "$morph.toughness = 2;",
                    "$morph.colors = [];",
                    "$morph.subtypes = [];",
                    "stack.objects = [];",
                ],
            );
            assert!(!output.contains("$morph.counter[\"+1/+1\"]"));
            assert!(keywords(&masked, "morph").is_empty());
            let (revealed, output) = run(source, 3, true, path);
            facts(
                &output,
                &[
                    "$morph.face_down = false;",
                    "$morph.counter[\"+1/+1\"] = 1;",
                    "$masked.face_down = true;",
                    "stack.objects = [];",
                ],
            );
            assert!(!output.contains("$masked.counter[\"+1/+1\"]"));
            assert_eq!(keywords(&revealed, "morph"), expected);
            assert!(keywords(&revealed, "masked").is_empty());
        }
    }
}

pub(crate) fn megamorph_requires_three_to_cast_and_the_exact_colored_turn_up_cost() {
    for path in PATHS {
        for (source, color, generic, ability) in [(NEMESIS, "blue", 12, 2), (AVEN, "white", 10, 3)]
        {
            let full = format!("{color}: 1, colorless: {generic}");
            let short_cast = source.replace(&full, "colorless: 2");
            reject(&short_cast, 1, path);
            let short_up =
                source.replace(&full, &format!("{color}: 1, colorless: {}", generic - 1));
            reject(&short_up, 3, path);
            let wrong_color = source.replace(&full, &format!("red: 1, colorless: {generic}"));
            reject(&wrong_color, 3, path);
            // A second turn-up cannot add a second counter or charge mana.
            let body = format!(
                "A activate $morph ability printed {ability}; A activate $masked ability printed {ability}; A activate $morph ability printed {ability}; A activate $morph ability printed {ability};"
            );
            reject(&actions(source, &body), usize::MAX, path);
            let (_, output) = run(source, 3, true, path);
            facts(&output, &["$morph.counter[\"+1/+1\"] = 1;"]);
        }
    }
}

pub(crate) fn nemesis_defender_and_sunstriker_flying_restrict_combat() {
    for path in PATHS {
        let mature = NEMESIS.replace(
            "zone = hand;",
            "zone = battlefield; controlled_since = before_current_turn;",
        );
        reject(
            &actions(&mature, "A attack [$morph] at B hold;"),
            usize::MAX,
            path,
        );
        let ground = AVEN.replace("state {", r#"definitions {
            card @ground { name = "Generic Ground Blocker"; types = [creature]; power = 0; toughness = 5; }
        }
        state {
            card @ground as $ground { owner = B; controller = B; zone = battlefield; }"#);
        let body = "A attack [$attacker] at B hold; B block [$ground -> $attacker];";
        reject(&actions(&ground, body), usize::MAX, path);
    }
}

pub(crate) fn equipment_grants_only_its_printed_keywords_and_moves_them() {
    let expected = [
        vec!["Double strike"],
        vec!["Double strike"],
        vec!["First strike", "Flying"],
        vec!["Flying", "Haste"],
        vec!["Flying", "Haste"],
        vec!["Flying"],
    ];
    for path in PATHS {
        for (source, expected) in EQUIPMENT.into_iter().zip(&expected) {
            let (initial, _) = run(&actions(source, "A pass priority;"), usize::MAX, true, path);
            assert!(keywords(&initial, "bear").is_empty());
            let (equipped, _) = run(source, 1, true, path);
            assert_eq!(keywords(&equipped, "bear"), *expected);
            let moving = source.replace("state {", "state {\n card \"Balduvian Bears\" as $second { owner = A; controller = A; zone = battlefield; }")
                .replace("colorless: 2", "colorless: 4").replace("colorless: 1", "colorless: 2");
            let body = "A activate $equipment ability printed 2 targeting $bear; A activate $equipment ability printed 2 targeting $second;";
            let (moved, _) = run(&actions(&moving, body), usize::MAX, true, path);
            assert!(keywords(&moved, "bear").is_empty());
            assert_eq!(keywords(&moved, "second"), *expected);
        }
    }
}

pub(crate) fn equip_requires_its_cost_own_creature_and_sorcery_timing() {
    for path in PATHS {
        for source in EQUIPMENT {
            let equip = "A activate $equipment ability printed 2 targeting $bear;";
            let short = if source.contains("colorless: 2") {
                source.replace("colorless: 2", "colorless: 1")
            } else {
                source.replace("colorless: 1", "colorless: 0")
            };
            reject(&actions(&short, equip), usize::MAX, path);
            let anchor = if source.contains("card @bear as $bear") {
                "card @bear as $bear { owner = A; controller = A;"
            } else {
                "card \"Balduvian Bears\" as $bear { owner = A; controller = A;"
            };
            assert!(source.contains(anchor), "equipment host anchor");
            let opposing = source.replace(
                anchor,
                &anchor.replace("owner = A; controller = A;", "owner = B; controller = B;"),
            );
            reject(&actions(&opposing, equip), usize::MAX, path);
            reject(
                &actions(
                    source,
                    "A activate $equipment ability printed 2 targeting $equipment;",
                ),
                usize::MAX,
                path,
            );
            let probe = r#"card @instant { name = "Generic Stack Timing Probe"; types = [instant]; oracle_text = "Draw a card."; }"#;
            let timing = if source.contains("definitions {") {
                source.replacen("definitions {", &format!("definitions {{ {probe}"), 1)
            } else {
                source.replacen(
                    "state {",
                    &format!("definitions {{ {probe} }}\nstate {{"),
                    1,
                )
            };
            reject(
                &actions(
                    &timing,
                    &format!("A cast @instant as $instant hold; {equip}"),
                ),
                usize::MAX,
                path,
            );
        }
    }
}

pub(crate) fn printed_combat_agrees_through_both_boundaries() {
    for source in EQUIPMENT.into_iter().chain([AVEN, NEMESIS]) {
        let (_, native) = run(source, usize::MAX, true, ExecutionPath::Native);
        let (_, recipient) = run(source, usize::MAX, true, ExecutionPath::PlayerView);
        assert_eq!(recipient, native);
    }
}

pub(crate) fn flying_equipment_rejects_ground_blockers_through_both_boundaries() {
    for path in PATHS {
        for source in &EQUIPMENT[2..] {
            let ground_definition = r#"  card @ground { name = "Generic Equipment Ground Blocker"; types = [creature]; power = 0; toughness = 5; }"#;
            let with_definition = if source.contains("definitions {") {
                source.replacen(
                    "definitions {",
                    &format!("definitions {{\n{ground_definition}"),
                    1,
                )
            } else {
                source.replacen(
                    "state {",
                    &format!("definitions {{\n{ground_definition}\n}}\nstate {{"),
                    1,
                )
            };
            let ground = with_definition.replacen(
                "state {",
                "state {\n card @ground as $ground { owner = B; controller = B; zone = battlefield; }",
                1,
            );
            reject(
                &actions(
                    &ground,
                    "A activate $equipment ability printed 2 targeting $bear; A attack [$bear] at B hold; B block [$ground -> $bear];",
                ),
                usize::MAX,
                path,
            );
        }
    }
}
