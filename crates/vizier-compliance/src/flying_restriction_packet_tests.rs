//! Oracle catalog counterexamples for the flying/restriction packet.
//! Recipient impact: existing Flying, block restriction, Adventure, source move,
//! sacrifice cost and upkeep payment shapes; no new representation. The cost
//! repair belongs to `compiler_activated` and composes the existing cost owner.
//! Paired `foundation.effects.sacrifice_land_return_source` and
//! `foundation.effects.sacrifice_land_return_source_unpaid` cover it.
//! `PlayerView` admission remains unverified on this pre-handoff worker base.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_magic::state::{ObjectRole, ZoneKind};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const EAGLE: &str = include_str!("../../../compliance/cases/sets/PCY/stormwatch-eagle.mtg");
const ORDER: &str = include_str!("testdata/order-of-midnight-alter-fate-probe.mtg");
const DIRIGIBLE: &str = include_str!("../../../compliance/cases/sets/MRD/goblin-dirigible.mtg");
const FLYERS: [&str; 8] = [
    "Stormwatch Eagle",
    "Nightshade Stinger",
    "Goblin Glider",
    "Kyren Glider",
    "Daggerclaw Imp",
    "Vampire Interloper",
    "Order of Midnight // Alter Fate",
    "Goblin Dirigible",
];

fn run(source: &str, count: usize, legal: bool) -> (ExecutedFixture, proto::ComplianceInput) {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        let mut names = FLYERS.to_vec();
        names.extend([
            "Forest",
            "Mountain",
            "Island",
            "Plains",
            "Swamp",
            "Grizzly Bears",
            "Balduvian Bears",
            "Urza's Bauble",
            "Soulless Revival",
        ]);
        CasePackCompiler::for_named_cards(&names).expect("Oracle catalog")
    });
    let mut parsed = parse_input(source, "flying-restriction-packet.mtg").expect("parse");
    parsed.actions.truncate(count);
    let pack = compiler.compile_fixture(&parsed).expect("compile");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let fixture = build_fixture(&input, pack).expect("fixture");
    let executed =
        execute_fixture(fixture, &input).unwrap_or_else(|error| panic!("{error:?}\n{source}"));
    assert_eq!(
        executed.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{:?}\n{source}",
        executed.report
    );
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    let preceding = input.actions.len() - usize::from(!legal);
    assert!(
        executed.report.outcomes[..preceding].iter().all(|outcome| {
            matches!(
                outcome.result(),
                proto::ActionResult::Committed
                    | proto::ActionResult::Suspended
                    | proto::ActionResult::Cancelled
            )
        }),
        "{:?}",
        executed.report
    );
    if legal {
        assert!(executed.report.replay_checked);
    } else {
        assert_eq!(
            executed.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
    }
    (executed, input)
}

fn facts(source: &str, count: usize, expected: &[&str]) {
    let (executed, input) = run(source, count, true);
    let output =
        serialize_observation(&observe(&executed, &input).expect("observe")).expect("facts");
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn object(executed: &ExecutedFixture, alias: &str) -> vizier_core::ObjectId {
    crate::observe::live_aliases(&executed.fixture.engine, &executed.lineages)[alias]
}

fn assert_zone(executed: &ExecutedFixture, alias: &str, expected: ZoneKind) {
    let state = executed.fixture.engine.state();
    let current = state.objects().get(object(executed, alias)).unwrap();
    assert_eq!(
        state
            .active_instance()
            .regions
            .get(current.location.region)
            .unwrap()
            .kind,
        expected
    );
}

fn assert_tapped(executed: &ExecutedFixture, alias: &str, expected: bool) {
    let current = executed
        .fixture
        .engine
        .state()
        .objects()
        .get(object(executed, alias))
        .unwrap();
    let ObjectRole::Permanent(permanent) = &current.role else {
        panic!("expected permanent")
    };
    assert_eq!(permanent.tapped, expected);
}

fn combat_case(name: &str, keyword: Option<&str>, subject_blocks: bool) -> String {
    let blocker_ability = keyword.map_or(String::new(), |keyword| {
        format!("abilities {{ keyword {keyword}; }}")
    });
    let (subject_player, other_player, body) = if subject_blocks {
        (
            "B",
            "A",
            "A attack [$other] at B hold; B block [$subject -> $other];",
        )
    } else {
        (
            "A",
            "B",
            "A attack [$subject] at B hold; B block [$other -> $subject];",
        )
    };
    format!(
        r#"compliance = 3;
id = "set.PCY.stormwatch-eagle";
case = "Flying and cannot-block boundaries";
rules = "mcr-2026-08-07"; oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {{
  card @other {{ name = "Generic Packet Combat Creature"; types = [creature];
    power = 0; toughness = 8; {blocker_ability} }}
}}
state {{
  card "{name}" as $subject {{ owner = {subject_player}; controller = {subject_player};
    zone = battlefield; controlled_since = before_current_turn; }}
  card @other as $other {{ owner = {other_player}; controller = {other_player};
    zone = battlefield; controlled_since = before_current_turn; }}
}}
actions {{ {body} }}"#
    )
}

pub(crate) fn catalog_flyers_enforce_evasion_and_block_restrictions() {
    for name in FLYERS {
        for keyword in [None, Some("flying"), Some("reach")] {
            run(
                &combat_case(name, keyword, false),
                usize::MAX,
                keyword.is_some(),
            );
        }
        let can_block = matches!(name, "Stormwatch Eagle" | "Goblin Dirigible");
        for keyword in [None, Some("flying")] {
            run(&combat_case(name, keyword, true), usize::MAX, can_block);
        }
    }
}

pub(crate) fn eagle_cost_is_paid_before_resolution_and_requires_a_controlled_land() {
    let (paid, _) = run(EAGLE, 1, true);
    assert_zone(&paid, "eagle", ZoneKind::Battlefield);
    assert_zone(&paid, "land", ZoneKind::Graveyard);
    facts(
        EAGLE,
        usize::MAX,
        &["$eagle.zone = B.hand;", "$land.zone = A.graveyard;"],
    );
    for source in [
        EAGLE.replace(
            "card \"Forest\" as $land",
            "card \"Grizzly Bears\" as $land",
        ),
        EAGLE.replace(
            "owner = A; controller = A; zone = battlefield; tapped = true;",
            "owner = B; controller = B; zone = battlefield; tapped = true;",
        ),
        EAGLE.replace("zone = battlefield; tapped = true;", "zone = graveyard;"),
    ] {
        run(&source, 1, false);
    }
    // Returning the source does not refund either cost of repeated activations.
    let source = EAGLE.replace(
        "state {",
        "state {\n card \"Forest\" as $second { owner = A; controller = A; zone = battlefield; }",
    );
    let source = actions(
        &source,
        "A activate $eagle ability printed 2 hold choosing { sacrifice = $land; };
         A activate $eagle ability printed 2 hold choosing { sacrifice = $second; };
         A pass priority; B pass priority; A pass priority; B pass priority;",
    );
    facts(
        &source,
        usize::MAX,
        &[
            "$eagle.zone = B.hand;",
            "$land.zone = A.graveyard;",
            "$second.zone = A.graveyard;",
            "stack.objects = [];",
        ],
    );
    let no_land = EAGLE.replace("zone = battlefield; tapped = true;", "zone = graveyard;");
    run(
        &actions(&no_land, "A activate $eagle ability printed 2;"),
        usize::MAX,
        false,
    );
    let reuse = actions(
        EAGLE,
        "A activate $eagle ability printed 2 hold choosing { sacrifice = $land; };
         A activate $eagle ability printed 2 hold choosing { sacrifice = $land; };",
    );
    run(&reuse, usize::MAX, false);
}

pub(crate) fn adventure_requires_own_graveyard_creature_and_exile_permission() {
    facts(
        ORDER,
        1,
        &["$target.zone = A.hand;", "$order.zone = exile;"],
    );
    facts(
        ORDER,
        usize::MAX,
        &[
            "$order.zone = battlefield;",
            "$order.power = 2;",
            "$order.toughness = 2;",
        ],
    );
    for source in [
        ORDER.replace(
            "card @target as $target",
            "card \"Urza's Bauble\" as $target",
        ),
        ORDER.replace(
            "owner = A; zone = graveyard;",
            "owner = B; zone = graveyard;",
        ),
        ORDER.replace("owner = A; zone = graveyard;", "owner = A; zone = hand;"),
        ORDER.replace(
            "owner = A; zone = graveyard;",
            "owner = A; controller = A; zone = battlefield;",
        ),
        ORDER.replace("target_group 1 = [$target];", "target_group 1 = [];"),
    ] {
        assert_ne!(
            source, ORDER,
            "Adventure rejection probe must change its input"
        );
        run(&source, 1, false);
    }
    let unpermitted = ORDER.replace(
        "as $order { owner = A; zone = hand; }",
        "as $order { owner = A; zone = exile; }",
    );
    run(&actions(&unpermitted, "A cast $order;"), usize::MAX, false);
    // If the Adventure's only target leaves, the card goes to the graveyard
    // rather than exile, and does not gain permission to cast from exile.
    let response = actions(
        ORDER,
        "A cast $order hold choosing { mode_group 1 = [mode 2]; target_group 1 = [$target]; };
         A cast \"Soulless Revival\" as $response targeting $target;
         A pass priority; B pass priority;",
    );
    facts(
        &response,
        usize::MAX,
        &["$target.zone = A.hand;", "$order.zone = A.graveyard;"],
    );
    let short = ORDER.replace("black: 2, colorless: 2", "black: 1, colorless: 1");
    run(&short, usize::MAX, false);
}

pub(crate) fn dirigible_untap_is_optional_costs_four_and_is_source_local() {
    // The source stays tapped through untap while its upkeep trigger is on the stack.
    for count in [5, 6] {
        let (executed, _) = run(DIRIGIBLE, count, true);
        assert_tapped(&executed, "dirigible", true);
    }
    facts(DIRIGIBLE, usize::MAX, &["$dirigible.tapped = false;"]);
    let declined = DIRIGIBLE.replace("B payment auto;", "B payment cancel;");
    facts(&declined, usize::MAX, &["$dirigible.tapped = true;"]);
    let fourth =
        "card \"Wastes\" as $b_wastes_4 { owner = B; controller = B; zone = battlefield; }";
    assert!(DIRIGIBLE.contains(fourth));
    let short = DIRIGIBLE.replace(fourth, "");
    run(&short, usize::MAX, false);
    let ordinary = DIRIGIBLE.replace("state {", "state {\n card \"Forest\" as $ordinary { owner = B; controller = B; zone = battlefield; tapped = true; }");
    facts(
        &actions(
            &ordinary,
            declined
                .split_once("actions {")
                .unwrap()
                .1
                .trim_end()
                .trim_end_matches('}'),
        ),
        usize::MAX,
        &["$dirigible.tapped = true;", "$ordinary.tapped = false;"],
    );
}
