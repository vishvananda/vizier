//! These Oracle cards compose existing token creation, keyword, sacrifice,
//! counted mana, improvise, echo and continuous modifier shapes. Owners include
//! `compiler_schedule_plan_token_creation`, `game::token_creation`,
//! `game::resolution_object_payment` and the existing combat/payment evaluators.
//! Positive/negative proof includes the assigned set cases and
//! `foundation.combat.defender_rejects_attacker`,
//! `foundation.combat.composed_islandwalk_rejects_blocker`,
//! `foundation.mana.improvise_colored_symbol`,
//! `foundation.effects.oracle_activated_shrink_expires` and
//! `foundation.turn.echo_declined_sacrifices_source`.
//! No representation or recipient mapping changes. Native execution and replay
//! here do not establish `PlayerView` admission; recipient support is unverified
//! on this lane pending the unified integration report.

use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! set_case {
    ($name:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $name, ".mtg"))
    };
}

const CORAL: &str = set_case!("M15/coral-barrier");
const DRONE: &str = include_str!("testdata/incubator-drone-mana-review.mtg");
const SUMMONER: &str = set_case!("OGW/scion-summoner");
const BUTCHER: &str = include_str!("testdata/brood-butcher-probe.mtg");
const SKY: &str = include_str!("testdata/sets-BFZ-eldrazi-skyspawner-mutation.mtg");
const REVERSE: &str = set_case!("AER/reverse-engineer");
const REACTOR: &str = set_case!("MSH/arc-reactor");
const HERMIT: &str = set_case!("ULG/deranged-hermit");

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Coral Barrier",
            "Incubator Drone",
            "Scion Summoner",
            "Craw Wurm",
            "Spatial Contortion",
            "Reach Through Mists",
            "Urza's Bauble",
            "Brood Butcher",
            "Eldrazi Skyspawner",
            "Giant Spider",
            "Reverse Engineer",
            "Arc Reactor",
            "Deranged Hermit",
            "Ornithopter",
            "Krosan Beast",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    })
}

fn actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{\n{actions}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn prefix(source: &str, marker: &str) -> String {
    format!("{}}}\n", source.split_once(marker).unwrap().0)
}

fn run(source: &str, rejected: bool) -> (ExecutedFixture, String) {
    let parsed = parse_input(source, "token-improvise-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let result =
        execute_fixture(fixture, &input).unwrap_or_else(|error| panic!("{error:?}\n{source}"));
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
        "{:?}\n{source}",
        result.report
    );
    let committed = input.actions.len() - usize::from(rejected);
    assert!(
        result.report.outcomes[..committed].iter().all(|outcome| {
            matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )
        }),
        "{:?}",
        result.report
    );
    if rejected {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        (result, String::new())
    } else {
        assert!(result.report.replay_checked);
        let facts = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
        (result, facts)
    }
}

fn facts(actual: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            actual.lines().any(|line| line == *fact),
            "missing {fact}\n{actual}"
        );
    }
}

fn keyword(result: &ExecutedFixture, alias: &str, name: &str) {
    let engine = &result.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &result.lineages);
    let keyword = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for(name)
        .unwrap();
    assert!(
        engine
            .current_characteristics(aliases[alias])
            .unwrap()
            .keywords
            .contains(&keyword)
    );
}

pub(crate) fn coral_barrier_defender_and_created_squid_landwalk() {
    let (result, actual) = run(&prefix(CORAL, "  A attack"), false);
    keyword(&result, "barrier", "Defender");
    keyword(&result, "created_token_1", "Islandwalk");
    facts(
        &actual,
        &[
            "$barrier.power = 1;",
            "$barrier.toughness = 3;",
            "$created_token_1.power = 1;",
            "$created_token_1.toughness = 1;",
            "$created_token_1.controller = A;",
            "$created_token_1.colors = [blue];",
            "$created_token_1.name = \"Squid Token\";",
            "$created_token_1.zone = battlefield;",
            "$barrier.zone = battlefield;",
            "$created_token_1.card_types = [\"Creature\"];",
            "$created_token_1.subtypes = [\"Squid\"];",
        ],
    );
    let ready = CORAL.replace(
        "zone = A.hand;",
        "zone = battlefield; controlled_since = before_current_turn;",
    );
    run(&actions(&ready, "A attack [$barrier] at B hold;"), true);
    let combat = CORAL;
    run(combat, true);
    run(&combat.replace("card \"Island\"", "card \"Forest\""), false);
    // Defender does not prevent blocking.
    let blocking = combat.replace("active = A", "active = B")
        .replace("holder = A; started_with = A", "holder = B; started_with = B")
        .replace("zone = A.hand;", "zone = battlefield; controlled_since = before_current_turn;")
        .replace("card @ground as $ground { owner = B; controller = B; zone = battlefield; }", "card @ground as $ground { owner = B; controller = B; zone = battlefield; controlled_since = before_current_turn; }");
    run(
        &actions(
            &blocking,
            "B attack [$ground] at A hold;\nA block [$barrier -> $ground];",
        ),
        false,
    );
}

pub(crate) fn scion_tokens_have_exact_characteristics_and_colorless_sacrifice_mana() {
    for (source, marker, alias) in [
        (DRONE, "  A pass priority;", "drone"),
        (SUMMONER, "  A pass priority;", "summoner"),
        (SKY, "  A attack", "entrant"),
        (BUTCHER, "  A activate", "butcher"),
    ] {
        let entered = prefix(source, marker);
        let (_, actual) = run(&entered, false);
        facts(
            &actual,
            &[
                "$created_token_1.controller = A;",
                "$created_token_1.name = \"Eldrazi Scion Token\";",
                "$created_token_1.colors = [];",
                "$created_token_1.card_types = [\"Creature\"];",
                "$created_token_1.subtypes = [\"Eldrazi\", \"Scion\"];",
                "$created_token_1.power = 1;",
                "$created_token_1.toughness = 1;",
            ],
        );
        assert!(actual.contains(&format!("${alias}.colors = [];")));
        assert!(!actual.contains("$created_token_2."), "one Scion per entry");
        // Devoid also applies before casting, despite the colored mana cost.
        let (_, hand) = run(&actions(source, "A pass priority;"), false);
        assert!(hand.contains(&format!("${alias}.colors = [];")));
        let local_cards = r#"
  card @exact { name = "Scion Exact Mana Proof"; mana_cost = [colorless 1]; types = [instant]; abilities { spell draw_cards 1; } }
  card @scion_draw { name = "Scion Draw"; types = [artifact]; }"#;
        let payment = if entered.contains("definitions {") {
            entered.replace("definitions {", &format!("definitions {{{local_cards}"))
        } else {
            entered.replace(
                "state {",
                &format!("definitions {{{local_cards}\n}}\n\nstate {{"),
            )
        };
        let payment = payment.replace("state {", "state {\n  card @exact as $exact { owner = A; zone = hand; }\n  card @scion_draw as $filler { owner = A; zone = library; }");
        let payment = format!(
            "{}  A activate $created_token_1 ability printed 1;\n  A cast $exact targeting A hold;\n  A payment spend colorless;\n  A payment commit;\n  A pass priority;\n  B pass priority;\n}}",
            payment.trim_end().strip_suffix('}').unwrap()
        );
        let (_, actual) = run(&payment, false);
        facts(
            &actual,
            &["$exact.zone = A.graveyard;", "$filler.zone = A.hand;"],
        );
        // Sacrifice removes the token; its ability worked immediately without
        // tapping or a summoning-sickness exemption.
        assert!(!actual.contains("$created_token_1."), "{actual}");
    }
}

pub(crate) fn skyspawner_flying_allows_reach_and_refuses_ground_blockers() {
    let (result, actual) = run(&prefix(SKY, "  A attack"), false);
    keyword(&result, "flyer", "Flying");
    keyword(&result, "entrant", "Flying");
    facts(
        &actual,
        &[
            "$entrant.zone = battlefield;",
            "$entrant.colors = [];",
            "$flyer.colors = [];",
            "$entrant.power = 2;",
            "$entrant.toughness = 1;",
        ],
    );
    let source = actions(
        SKY,
        "A cast $entrant;\nA attack [$flyer] at B hold;\nB block [$ground -> $flyer];",
    );
    run(&source, true);
    let source = source.replace(
        "\"Dwarven Trader\" as $ground",
        "\"Giant Spider\" as $ground",
    );
    run(&source, false);
}

pub(crate) fn reverse_engineer_and_reactor_improvise_payment_restrictions() {
    run(REVERSE, false);
    let (_, ordinary) = run(&REVERSE.replace("blue: 2", "blue: 2, colorless: 3"), false);
    facts(
        &ordinary,
        &[
            "$artifact_one.tapped = false;",
            "$artifact_two.tapped = false;",
            "$artifact_three.tapped = false;",
            "A.cards_drawn = 3;",
        ],
    );
    // More artifacts cannot substitute for the second blue symbol.
    let missing_blue = REVERSE.replace("blue: 2", "blue: 1").replace(
        "state {",
        "state {\n  card \"Urza's Bauble\" as $extra { owner = A; controller = A; zone = battlefield; }",
    );
    run(&missing_blue, true);
    for invalid in [
        REVERSE.replace(
            "card \"Urza's Bauble\" as $artifact_one",
            "card \"Seal of Cleansing\" as $artifact_one",
        ),
        REVERSE.replace("tapped = false;", "tapped = true;"),
        REVERSE.replace(
            "as $artifact_one { owner = A; controller = A;",
            "as $artifact_one { owner = B; controller = B;",
        ),
    ] {
        run(&invalid, true);
    }
    let (result, actual) = run(REACTOR, false);
    facts(
        &actual,
        &[
            "$entering.tapped = true;",
            "$artifact_one.tapped = true;",
            "$artifact_two.tapped = true;",
            "$artifact_three.tapped = true;",
            "$mana_source.tapped = true;",
            "$payment.counter[\"+1/+1\"] = 3;",
        ],
    );
    assert_eq!(result.report.category, CaseCategory::Legal);
    let invalid = REACTOR.trim_end().strip_suffix('}').unwrap().to_owned()
        + "  A activate $entering ability printed 3;\n}";
    run(&invalid, true);
    // Counted mana is exactly three, and a tapped source cannot be reused.
    let short = REACTOR.replace("mana A = { colorless: 2 };", "mana A = {};");
    run(
        &actions(
            &short,
            "A activate $mana_source ability printed 3;\nA cast $payment choosing { variable x = 4; };",
        ),
        true,
    );
    run(
        &actions(
            REACTOR,
            "A activate $mana_source ability printed 3;\nA activate $mana_source ability printed 3;",
        ),
        true,
    );
}

pub(crate) fn brood_butcher_cost_target_repeated_activation_and_expiration() {
    let (_, expired) = run(BUTCHER, false);
    facts(
        &expired,
        &[
            "$target.power = 3;",
            "$target.toughness = 3;",
            "turn.number = 3;",
        ],
    );
    let active = prefix(BUTCHER, "  A attack");
    let active = active.as_str();
    let (_, actual) = run(active, false);
    facts(
        &actual,
        &[
            "$fodder.zone = A.graveyard;",
            "$target.power = 1;",
            "$target.toughness = 1;",
        ],
    );
    let source = active.replace("card \"Barbarian Horde\" as $target {", "card \"Dwarven Trader\" as $second { owner = A; controller = A; zone = battlefield; }\n  card \"Barbarian Horde\" as $target { counters = {\"+1/+1\": 4};")
        .replace("black: 2, green: 2", "black: 3, green: 3");
    let repeated = source.trim_end().strip_suffix('}').unwrap().to_owned()
        + "  A activate $butcher ability printed 3 targeting $target choosing { sacrifice = $second; };\n}";
    let (_, actual) = run(&repeated, false);
    facts(
        &actual,
        &[
            "$target.power = 3;",
            "$target.toughness = 3;",
            "$second.zone = A.graveyard;",
        ],
    );
    let self_sacrifice = active.replace("sacrifice = $fodder", "sacrifice = $butcher");
    let (_, actual) = run(&self_sacrifice, false);
    facts(
        &actual,
        &["$butcher.zone = A.graveyard;", "$target.power = 1;"],
    );
    let (_, actual) = run(
        &active.replace("targeting $target", "targeting $butcher"),
        false,
    );
    facts(&actual, &["$butcher.power = 1;", "$butcher.toughness = 1;"]);
    run(
        &active.replace("sacrifice = $fodder", "sacrifice = $target"),
        true,
    );
    run(
        &active.replace("black: 2, green: 2", "black: 2, green: 1"),
        true,
    );
    let expired = active
        .replace(
            "phase = precombat_main; step = none;",
            "phase = ending; step = end;",
        )
        .replace("  A cast $butcher;\n", "")
        .replace(
            "zone = A.hand;",
            "zone = battlefield; controlled_since = before_current_turn;",
        );
    let expired = expired.trim_end().strip_suffix('}').unwrap().to_owned()
        + "  A pass priority;\n  B pass priority;\n}";
    let (_, actual) = run(&expired, false);
    facts(
        &actual,
        &[
            "$target.power = 3;",
            "$target.toughness = 3;",
            "turn.number = 3;",
        ],
    );
}

pub(crate) fn deranged_hermit_echo_decline_and_global_squirrel_bonus() {
    let (_, actual) = run(HERMIT, false);
    facts(
        &actual,
        &[
            "$echo_source.zone = battlefield;",
            "$opposing_squirrel.power = 3;",
        ],
    );
    assert!(
        !actual.contains("$created_token_5."),
        "exactly four Squirrels"
    );
    facts(&actual, &["$hermit.power = 1;", "$hermit.toughness = 1;"]);
    let (_, declined) = run(
        &HERMIT.replace("B payment auto;", "B payment cancel;"),
        false,
    );
    facts(
        &declined,
        &[
            "$echo_source.zone = B.graveyard;",
            "$opposing_squirrel.power = 2;",
            "$created_token_1.power = 2;",
            "$created_token_4.power = 2;",
        ],
    );
    // A full turn spent under its controller does not incur echo again.
    let old = HERMIT.replace("zone = battlefield; }\n  card \"Deranged Hermit\"", "zone = battlefield; controlled_since = before_current_turn; }\n  card \"Deranged Hermit\"")
        .replace("  B payment auto;\n", "");
    run(&old, false);
}
