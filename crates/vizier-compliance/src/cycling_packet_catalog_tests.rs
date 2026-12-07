//! Catalog-card counterexamples supplement the canonical cycling packet cases.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_magic::state::CardSubstrate;
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const MOOGLE: &str = include_str!("testdata/cloudbound-moogle-probe.mtg");
const SHEPHERD: &str = include_str!("testdata/winged-shepherd-probe.mtg");
const ENT: &str = include_str!("../../../compliance/cases/sets/LTR/generous-ent.mtg");
const STRIDER: &str = include_str!("testdata/orchard-strider-probe.mtg");
const SERPENT: &str = include_str!("testdata/lava-serpent-probe.mtg");
const GIGAS: &str = include_str!("testdata/hill-gigas-probe.mtg");
const CHARGER: &str = include_str!("testdata/furnace-host-charger-probe.mtg");
const RIVERWINDER: &str = include_str!("testdata/striped-riverwinder-probe.mtg");

struct Result {
    executed: crate::ExecutedFixture,
    input: vizier_protocol::vizier::test::compliance::v1::ComplianceInput,
}

impl Result {
    fn observation(&self) -> String {
        serialize_observation(&observe(&self.executed, &self.input).unwrap()).unwrap()
    }
}

fn session() -> impl FnMut(&str, CaseCategory) -> Result {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Cloudbound Moogle",
        "Winged Shepherd",
        "Generous Ent",
        "Orchard Strider",
        "Lava Serpent",
        "Hill Gigas",
        "Furnace Host Charger",
        "Striped Riverwinder",
        "Fortress Crab",
        "Suntail Hawk",
        "Murder",
        "Maze of Ith",
        "Ornithopter",
        "Alpine Meadow",
        "Woodland Chasm",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ])
    .unwrap();
    let mut packs = std::collections::BTreeMap::new();
    move |source, expected| {
        let parsed = parse_input(source, "cycling-packet.mtg").unwrap();
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).unwrap())
            .clone();
        let input = elaborate_input(parsed, &pack).unwrap();
        let fixture = build_fixture(&input, pack).unwrap();
        let result = execute_fixture(fixture, &input).unwrap();
        assert_eq!(
            result.report.category, expected,
            "{:?}",
            result.report.diagnostic
        );
        assert_eq!(result.report.outcomes.len(), input.actions.len());
        if expected == CaseCategory::Illegal {
            assert!(
                result.report.outcomes[..input.actions.len() - 1]
                    .iter()
                    .all(|outcome| outcome.result() != ActionResult::Rejected)
            );
            assert_eq!(
                result.report.outcomes.last().unwrap().result(),
                ActionResult::Rejected
            );
        } else {
            assert!(result.report.replay_checked);
        }
        Result {
            executed: result,
            input,
        }
    }
}

fn with_actions(source: &str, actions: &str) -> String {
    let header = source.split_once("actions {").unwrap().0;
    format!("{header}actions {{ {actions} }}")
}

fn with_mana(source: &str, mana: &str) -> String {
    let start = source.find("  mana A = ").unwrap();
    let end = start + source[start..].find(';').unwrap() + 1;
    format!(
        "{}  mana A = {{ {mana} }};{}",
        &source[..start],
        &source[end..]
    )
}

pub(crate) fn cycling_pays_exact_cost_discards_before_resolution_and_is_hand_only() {
    let mut run = session();
    for (source, ordinal, mana, wrong_mana) in [
        (SHEPHERD, 2, "white: 1", "blue: 1"),
        (SERPENT, 2, "colorless: 2", "colorless: 1"),
        (RIVERWINDER, 2, "blue: 1", "white: 1"),
        (MOOGLE, 3, "colorless: 2", "colorless: 1"),
        (ENT, 3, "colorless: 1", "colorless: 0"),
        (STRIDER, 2, "green: 1, colorless: 1", "colorless: 2"),
        (GIGAS, 2, "colorless: 2", "colorless: 1"),
        (CHARGER, 2, "colorless: 2", "colorless: 1"),
    ] {
        let source = with_mana(source, mana);
        let activation = format!("A activate $cycler ability printed {ordinal} hold;");
        let held = with_actions(&source, &activation);
        let result = run(&held, CaseCategory::Legal);
        let engine = &result.executed.fixture.engine;
        assert_eq!(
            region_objects(engine, vizier_magic::state::ZoneKind::Graveyard),
            1
        );
        assert_eq!(
            region_objects(engine, vizier_magic::state::ZoneKind::Stack),
            1
        );
        let player = result.executed.fixture.players["A"];
        assert_eq!(
            engine.state().active_instance().players[&player]
                .turn_usage
                .cards_drawn
                .get(),
            0
        );
        // Only the card in hand pays discard. A second activation cannot use
        // the new graveyard incarnation, even while its first ability waits.
        let repeated = with_actions(&source, &format!("{activation}{activation}"));
        run(&repeated, CaseCategory::Illegal);
        run(&with_mana(&held, wrong_mana), CaseCategory::Illegal);
        let battlefield = held.replace(
            "as $cycler { owner = A; controller = A; zone = hand; }",
            "as $cycler { owner = A; controller = A; zone = battlefield; }",
        );
        run(&battlefield, CaseCategory::Illegal);
    }
}

pub(crate) fn typecycling_restricts_search_and_can_fail_to_find_then_shuffle() {
    let mut run = session();
    for (source, ordinal, matching, wrong) in [
        (MOOGLE, 3, "$plains", "$other"),
        (ENT, 3, "$forest", "$other"),
        (STRIDER, 2, "$basic", "$nonbasic"),
        (GIGAS, 2, "$mountain", "$other"),
        (CHARGER, 2, "$mountain", "$other"),
    ] {
        let activate = format!("A activate $cycler ability printed {ordinal};");
        let source = source.replace(
            "card \"Plains\" as $nonbasic",
            "card \"Maze of Ith\" as $nonbasic",
        );
        let source = with_actions(
            &source,
            &format!("{activate} A choose for $cycler choice 0 = {matching};"),
        );
        let output = run(&source, CaseCategory::Legal).observation();
        assert!(
            output.contains(&format!("{matching}.zone = A.hand;")),
            "{output}"
        );
        assert!(output.contains("A.library.identity_epoch = 1;"), "{output}");
        let invalid = with_actions(
            &source,
            &format!("{activate} A choose for $cycler choice 0 = {wrong};"),
        );
        run(&invalid, CaseCategory::Illegal);
        let declined = with_actions(
            &source,
            &format!("{activate} A choose for $cycler choice 0 = [];"),
        );
        let output = run(&declined, CaseCategory::Legal).observation();
        assert!(output.contains("$cycler.zone = A.graveyard;"), "{output}");
        assert!(
            output.contains(&format!("{matching}.zone = A.library;")),
            "{output}"
        );
        assert!(output.contains("A.library.identity_epoch = 1;"), "{output}");
        assert!(output.contains("A.cards_drawn = 0;"), "{output}");
    }
}

pub(crate) fn flying_and_hexproof_apply_to_the_catalog_creatures() {
    let mut run = session();
    for (source, name) in [(MOOGLE, "Cloudbound Moogle"), (SHEPHERD, "Winged Shepherd")] {
        assert!(source.contains("state {"), "cycling state anchor");
        let source = source.replacen("state {", &format!(r#"state {{
  card "{name}" as $subject {{ owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }}
  card "Fortress Crab" as $ground {{ owner = B; controller = B; zone = battlefield; }}
"#), 1);
        let blocked = with_actions(
            &source,
            "A attack [$subject] at B hold; B block [$ground -> $subject];",
        );
        assert_eq!(
            run(&blocked, CaseCategory::Illegal)
                .executed
                .report
                .diagnostic
                .as_deref(),
            Some("illegal_blocker")
        );
        let ground = "card \"Fortress Crab\" as $ground";
        assert!(blocked.contains(ground), "printed ground blocker anchor");
        let flying_blocker = blocked.replace(ground, "card \"Suntail Hawk\" as $ground");
        assert_ne!(flying_blocker, blocked);
        run(&flying_blocker, CaseCategory::Legal);
    }
    run(RIVERWINDER, CaseCategory::Illegal);
    let prefix = with_actions(RIVERWINDER, "A activate $cycler ability printed 2;");
    let output = run(&prefix, CaseCategory::Legal).observation();
    for fact in [
        "$cycler.zone = A.graveyard;",
        "$drawn.zone = A.hand;",
        "A.cards_drawn = 1;",
    ] {
        assert!(output.contains(fact), "{output}");
    }
    let pinger = r#"  card @pinger { name = "Generic Targeted Pinger"; types = [artifact]; abilities { activated deal_damage target 1 { mana_cost = []; taps_source = true; } } }"#;
    let source = if RIVERWINDER.contains("definitions {") {
        RIVERWINDER.replacen("definitions {", &format!("definitions {{\n{pinger}"), 1)
    } else {
        RIVERWINDER.replacen(
            "state {",
            &format!("definitions {{\n{pinger}\n}}\nstate {{"),
            1,
        )
    };
    assert!(
        source.contains("mana A = { blue: 1 };"),
        "cycling payment anchor"
    );
    let source = source
        .replacen(
            "state {",
            "state {\n  card @pinger as $pinger { owner = B; controller = B; zone = battlefield; }",
            1,
        )
        .replacen(
            "mana A = { blue: 1 };",
            "mana A = { blue: 1, black: 2, colorless: 1 };",
            1,
        );
    for (action, category) in [
        (
            "A cast \"Murder\" as $removal targeting $riverwinder;",
            CaseCategory::Legal,
        ),
        (
            "B cast \"Murder\" as $removal targeting $riverwinder;",
            CaseCategory::Illegal,
        ),
        (
            "B activate $pinger ability printed 1 targeting $riverwinder;",
            CaseCategory::Illegal,
        ),
    ] {
        let source = with_actions(
            &source,
            &format!("A activate $cycler ability printed 2; {action}"),
        );
        let result = run(&source, category);
        if category == CaseCategory::Legal {
            let output = result.observation();
            assert!(output.contains("A.cards_drawn = 1;"), "{output}");
        }
    }
}

pub(crate) fn entry_counters_target_self_or_opponent_and_food_pays_costs() {
    let mut run = session();
    for target in ["$entrant", "$target"] {
        let source = with_actions(
            MOOGLE,
            &format!(
                "A cast $entrant; A choose for $entrant choice 0 = {target}; A pass priority; B pass priority;"
            ),
        );
        let source = if target == "$target" {
            source.replace(
                "as $target { owner = A; controller = A",
                "as $target { owner = B; controller = B",
            )
        } else {
            source
        };
        let output = run(&source, CaseCategory::Legal).observation();
        assert!(
            output.contains(&format!("{target}.counter[\"+1/+1\"] = 1;")),
            "{output}"
        );
    }
    for (source, count) in [(ENT, 1), (STRIDER, 2)] {
        let cast = with_actions(source, "A cast $entrant;");
        let output = run(&cast, CaseCategory::Legal).observation();
        for index in 1..=count {
            for fact in [
                "zone = battlefield;",
                "card_types = [\"Artifact\"];",
                "subtypes = [\"Food\"];",
                "colors = [];",
                "controller = A;",
            ] {
                assert!(
                    output.contains(&format!("$created_token_{index}.{fact}")),
                    "{output}"
                );
            }
        }
        let activate = "A cast $entrant; A activate $created_token_1 ability printed 1;";
        let source = with_actions(source, activate);
        let output = run(&source, CaseCategory::Legal).observation();
        assert!(output.contains("A.life = 23;"), "{output}");
        let held = with_actions(
            &source,
            "A cast $entrant; A activate $created_token_1 ability printed 1 hold;",
        );
        let result = run(&held, CaseCategory::Legal);
        let engine = &result.executed.fixture.engine;
        assert_eq!(
            region_objects(engine, vizier_magic::state::ZoneKind::Stack),
            1
        );
        let remaining = engine
            .state()
            .objects()
            .iter()
            .filter(|(_, object)| {
                matches!(
                    object
                        .representation
                        .card_like()
                        .map(|card| &card.substrate),
                    Some(CardSubstrate::Token { .. })
                )
            })
            .count();
        // Sacrifice consumes the token before its ability grants any life.
        assert_eq!(remaining, count - 1);
        let player = result.executed.fixture.players["A"];
        assert_eq!(
            engine.state().active_instance().players[&player].life.get(),
            20
        );
        let poor = with_mana(
            &source,
            if count == 1 {
                "green: 1, colorless: 6"
            } else {
                "green: 2, colorless: 5"
            },
        );
        run(&poor, CaseCategory::Illegal);
    }
}

fn region_objects(
    engine: &vizier_magic::MagicEngine,
    kind: vizier_magic::state::ZoneKind,
) -> usize {
    engine
        .state()
        .active_instance()
        .regions
        .iter()
        .filter(|(_, region)| region.kind == kind)
        .map(|(_, region)| region.loose_objects.len())
        .sum()
}
