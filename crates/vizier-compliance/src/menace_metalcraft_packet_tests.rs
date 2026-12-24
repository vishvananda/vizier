//! Recipient impact: these cards compose existing keyword, Adventure, Soulshift,
//! additional-cost, source-counter and continuous metalcraft shapes. No new
//! representation, visibility or continuation is introduced. `vizier-magic` owns
//! combat restrictions, casting, triggered effects and continuous evaluation;
//! `vizier-content-magic-compiler` owns Oracle recognition and lowering.
//! Positive/negative proof: `foundation.combat.menace_allows_two_blockers` /
//! `foundation.combat.menace_rejects_single_blocker`,
//! `foundation.effects.soulshift_inclusive` / `foundation.effects.soulshift_declines`,
//! `foundation.effects.discard_sacrifice_draw_costs_before_resolution` /
//! `foundation.effects.discard_sacrifice_draw_rejects_empty_hand`, and
//! `foundation.metalcraft.stats_three_entering` /
//! `foundation.metalcraft.stats_two_near_miss`. Local recipient tests
//! cover initialization, suspended choices, payment, departure and resolution;
//! unified integration admission remains unverified.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const HUNTER: &str =
    include_str!("../../../compliance/cases/sets/WOE/two-headed-hunter-twice-the-rage.mtg");
const NEONATE: &str = include_str!("../../../compliance/cases/sets/SOI/insolent-neonate.mtg");
const KAMI: &str = include_str!("testdata/vine-kami-legacy.mtg");
const BULLY: &str = include_str!("../../../compliance/cases/sets/WAR/iron-bully.mtg");
const RESEARCHER: &str = include_str!("../../../compliance/cases/sets/STX/blood-researcher.mtg");
const RHINO: &str = include_str!("testdata/razorfield-rhino-probe.mtg");
const RECRUIT: &str = include_str!("testdata/ardent-recruit-probe.mtg");

fn run(source: &str, count: usize, expected: CaseCategory) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Two-Headed Hunter // Twice the Rage",
            "Insolent Neonate",
            "Vine Kami",
            "Iron Bully",
            "Blood Researcher",
            "Vital Surge",
            "Razorfield Rhino",
            "Ardent Recruit",
            "Smelt",
            "Forest",
            "Mountain",
        ])
        .unwrap()
    });
    let mut parsed = parse_input(source, "menace-metalcraft-packet.mtg").unwrap();
    parsed.actions.truncate(count);
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut fixture = build_fixture(&input, pack).unwrap();
    fixture
        .engine
        .set_execution_mode(vizier_magic::ExecutionMode::Checked);
    let result = execute_fixture(fixture, &input).unwrap();
    assert_eq!(result.report.category, expected, "{:?}", result.report);
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    let preceding = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
    assert!(
        result.report.outcomes[..preceding].iter().all(|outcome| {
            matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )
        }),
        "{:?}",
        result.report
    );
    if expected == CaseCategory::Legal {
        assert!(result.report.replay_checked);
    } else {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
    }
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn compare_views(source: &str, expected: u8) {
    let mut session = crate::adapter::fixture_session_for_sources(&[source.as_bytes()]).unwrap();
    let native = session(
        source.as_bytes(),
        "packet.mtg",
        crate::ExecutionPath::Native,
    );
    let recipient = session(
        source.as_bytes(),
        "packet.mtg",
        crate::ExecutionPath::PlayerView,
    );
    assert_eq!(
        native.code,
        expected,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    assert_eq!(
        recipient.code,
        expected,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    if expected == 0 {
        assert_eq!(recipient.output, native.output);
    }
}

fn menace_combat(card: &str, two: bool) -> String {
    let base = include_str!(
        "../../../compliance/cases/foundation/03-combat/menace-rejects-single-blocker.mtg"
    );
    let source = replaced(
        base,
        "card \"Boggart Brute\" as $attacker",
        &format!("card \"{card}\" as $attacker"),
    );
    if two {
        let source = replaced(
            &source,
            "\n}\n\nactions {",
            "\n  card \"Balduvian Bears\" as $second { owner = B; controller = B; zone = battlefield; }\n}\n\nactions {",
        );
        replaced(
            &source,
            "B block [$blocker -> $attacker]",
            "B block [$blocker -> $attacker, $second -> $attacker]",
        )
    } else {
        source
    }
}

/// A replacement in a case script that changes nothing tests the wrong case.
fn replaced(source: &str, from: &str, to: &str) -> String {
    assert!(source.contains(from), "the case no longer has {from:?}");
    source.replace(from, to)
}

fn each_catalog_menace_card_refuses_one_and_allows_two_blockers() {
    for card in [
        "Two-Headed Hunter // Twice the Rage",
        "Insolent Neonate",
        "Vine Kami",
        "Iron Bully",
        "Blood Researcher",
    ] {
        run(
            &menace_combat(card, false),
            usize::MAX,
            CaseCategory::Illegal,
        );
        run(&menace_combat(card, true), usize::MAX, CaseCategory::Legal);
    }
}

fn neonate_pays_both_costs_before_drawing_and_cannot_repeat() {
    facts(
        &run(NEONATE, 1, CaseCategory::Legal),
        &[
            "$neonate.zone = A.graveyard;",
            "$pitch.zone = A.graveyard;",
            "$drawn.zone = A.library;",
            "$draw.zone = stack;",
        ],
    );
    let body = "A activate $neonate ability printed 2 hold creating $draw choosing { discard = $pitch; };\nA activate $neonate ability printed 2;";
    run(&actions(NEONATE, body), usize::MAX, CaseCategory::Illegal);
    let empty = NEONATE.replace(
        "  card \"Forest\" as $pitch { owner = A; zone = hand; }\n",
        "",
    );
    run(
        &actions(&empty, "A activate $neonate ability printed 2;"),
        usize::MAX,
        CaseCategory::Illegal,
    );
    let stolen = NEONATE.replace(
        "$neonate { owner = A; controller = A;",
        "$neonate { owner = B; controller = A;",
    );
    facts(
        &run(&stolen, usize::MAX, CaseCategory::Legal),
        &[
            "$neonate.zone = B.graveyard;",
            "$pitch.zone = A.graveyard;",
            "$drawn.zone = A.hand;",
        ],
    );
}

fn vine_kami_soulshift_is_optional_and_filters_the_target() {
    let declined = KAMI.replace("A choose for $kami choice 0 = $kami;", "A cancel decision;");
    facts(
        &run(&declined, usize::MAX, CaseCategory::Legal),
        &[
            "$kami.zone = A.graveyard;",
            "$spirit.zone = A.graveyard;",
            "stack.objects = [];",
        ],
    );
    let first_choice =
        "A cast @destroy as $removal targeting $kami; A choose for $kami choice 0 = $spirit;";
    for invalid in [
        KAMI.replace("mana_cost = [generic 6]", "mana_cost = [generic 7]"),
        KAMI.replace("subtypes = [spirit]", "subtypes = [human]"),
        KAMI.replace(
            "$spirit { owner = A; zone = A.graveyard;",
            "$spirit { owner = B; zone = B.graveyard;",
        ),
    ] {
        let invalid = invalid
            .replace("definitions {", "definitions {\n  card @valid { name = \"Generic Alternate Soulshift Target\"; types = [creature]; subtypes = [spirit]; power = 1; toughness = 1; mana_cost = [generic 6]; }")
            .replace("state {", "state {\n  card @valid as $valid { owner = A; zone = A.graveyard; }");
        run(
            &actions(&invalid, first_choice),
            usize::MAX,
            CaseCategory::Illegal,
        );
    }
    let smaller = KAMI.replace("mana_cost = [generic 6]", "mana_cost = [generic 5]");
    facts(
        &run(&smaller, usize::MAX, CaseCategory::Legal),
        &["$spirit.zone = A.hand;"],
    );
    let self_target = actions(
        KAMI,
        "A cast @destroy as $removal targeting $kami; A choose for $kami choice 0 = $kami;",
    );
    run(&self_target, usize::MAX, CaseCategory::Illegal);
}

fn iron_bully_can_target_itself_or_an_opposing_creature() {
    let self_target = BULLY.replace("choice 0 = $ally", "choice 0 = $bully");
    facts(
        &run(&self_target, usize::MAX, CaseCategory::Legal),
        &[
            "$bully.counter[\"+1/+1\"] = 1;",
            "$bully.power = 2;",
            "$bully.toughness = 2;",
            "$ally.power = 2;",
            "$ally.toughness = 3;",
        ],
    );
    let opposing = BULLY.replace(
        "$ally { owner = A; controller = A;",
        "$ally { owner = B; controller = B;",
    );
    facts(
        &run(&opposing, usize::MAX, CaseCategory::Legal),
        &[
            "$ally.counter[\"+1/+1\"] = 1;",
            "$ally.power = 3;",
            "$ally.toughness = 4;",
        ],
    );
}

fn metalcraft_counts_the_rhino_and_tracks_entry_departure_and_controller() {
    for (source, alias, base, boosted, remove) in [
        (RHINO, "rhino", 4, 6, "$relic2"),
        (RECRUIT, "recruit", 1, 3, "$relic3"),
    ] {
        let removal = source.replace("state {", "state {\n  mana A = { red: 1 };");
        let output = run(
            &actions(
                &removal,
                &format!("A cast \"Smelt\" as $removal targeting {remove};"),
            ),
            usize::MAX,
            CaseCategory::Legal,
        );
        facts(
            &output,
            &[
                &format!("${alias}.power = {base};"),
                &format!("${alias}.toughness = {base};"),
                &format!("{remove}.zone = A.graveyard;"),
            ],
        );
        let entering = source.replace(
            &format!("{remove} {{ owner = A; controller = A; zone = battlefield;"),
            &format!("{remove} {{ owner = A; zone = hand;"),
        );
        facts(
            &run(
                &actions(&entering, "A pass priority;"),
                usize::MAX,
                CaseCategory::Legal,
            ),
            &[
                &format!("${alias}.power = {base};"),
                &format!("${alias}.toughness = {base};"),
            ],
        );
        facts(
            &run(
                &actions(&entering, &format!("A cast {remove};")),
                usize::MAX,
                CaseCategory::Legal,
            ),
            &[
                &format!("${alias}.power = {boosted};"),
                &format!("${alias}.toughness = {boosted};"),
            ],
        );
        let opposing = source.replace(
            &format!("{remove} {{ owner = A; controller = A;"),
            &format!("{remove} {{ owner = A; controller = B;"),
        );
        facts(
            &run(
                &actions(&opposing, "A pass priority;"),
                usize::MAX,
                CaseCategory::Legal,
            ),
            &[&format!("${alias}.power = {base};")],
        );
    }
}

fn hunter_exiles_before_main_face_cast_and_double_strike_expires() {
    facts(
        &run(HUNTER, 3, CaseCategory::Legal),
        &["$hunter.zone = exile;"],
    );
    let output = run(HUNTER, usize::MAX, CaseCategory::Legal);
    facts(
        &output,
        &[
            "$hunter.zone = battlefield;",
            "$blocker.zone = B.graveyard;",
            "$ally.zone = A.graveyard;",
            "$next_attacker.zone = B.graveyard;",
            "turn.number = 3;",
        ],
    );
    let recast = actions(
        HUNTER,
        "A cast $hunter choosing { mode_group 1 = [mode 2]; target_group 1 = [$ally]; }; A cast $hunter choosing { mode_group 1 = [mode 2]; target_group 1 = [$ally]; };",
    );
    run(&recast, usize::MAX, CaseCategory::Illegal);
}

#[test]
fn researcher_records_one_counter_per_event_for_each_controller() {
    facts(
        &run(RESEARCHER, usize::MAX, CaseCategory::Legal),
        &[
            "A.life = 26;",
            "B.life = 23;",
            "$researcher.counter[\"+1/+1\"] = 2;",
            "$opponent.counter[\"+1/+1\"] = 1;",
        ],
    );
    compare_views(RESEARCHER, 0);
}

fn hunter_agrees_through_recipient_views() {
    compare_views(HUNTER, 0);
}

fn neonate_agrees_through_recipient_views() {
    compare_views(NEONATE, 0);
}

fn entry_counters_agree_through_recipient_views() {
    compare_views(BULLY, 0);
}

fn metalcraft_agrees_through_recipient_views() {
    compare_views(RHINO, 0);
    compare_views(RECRUIT, 0);
}

fn menace_agrees_through_recipient_views() {
    compare_views(&menace_combat("Vine Kami", false), 1);
    compare_views(&menace_combat("Vine Kami", true), 0);
}

fn optional_soulshift_agrees_through_recipient_views() {
    compare_views(KAMI, 0);
    compare_views(
        &KAMI.replace("A choose for $kami choice 0 = $kami;", "A cancel decision;"),
        0,
    );
}

pub(crate) fn assert_menace_contract() {
    each_catalog_menace_card_refuses_one_and_allows_two_blockers();
    menace_agrees_through_recipient_views();
}

pub(crate) fn assert_neonate_contract() {
    neonate_pays_both_costs_before_drawing_and_cannot_repeat();
    neonate_agrees_through_recipient_views();
}

pub(crate) fn assert_soulshift_contract() {
    vine_kami_soulshift_is_optional_and_filters_the_target();
    optional_soulshift_agrees_through_recipient_views();
}

pub(crate) fn assert_entry_counter_contract() {
    iron_bully_can_target_itself_or_an_opposing_creature();
    entry_counters_agree_through_recipient_views();
}

pub(crate) fn assert_metalcraft_contract() {
    metalcraft_counts_the_rhino_and_tracks_entry_departure_and_controller();
    metalcraft_agrees_through_recipient_views();
}

pub(crate) fn assert_adventure_contract() {
    hunter_exiles_before_main_face_cast_and_double_strike_expires();
    hunter_agrees_through_recipient_views();
}
