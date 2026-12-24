use crate::content::FixturePackKey;
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, parse_input,
};
use std::{cell::RefCell, collections::BTreeMap};
use vizier_protocol::vizier::test::compliance::v1 as proto;

struct PacketCompiler {
    compiler: CasePackCompiler,
    packs: RefCell<BTreeMap<(FixturePackKey, String), vizier_magic::CardPack>>,
}

const INFERNO: &str = include_str!("../../../compliance/cases/sets/HOU/inferno-jet.mtg");
const WALL: &str = include_str!("../../../compliance/cases/sets/HOU/moaning-wall.mtg");
const LIZARD: &str = include_str!("../../../compliance/cases/sets/TLA/mongoose-lizard.mtg");
const STORM: &str = include_str!("../../../compliance/cases/sets/ONS/starstorm.mtg");
const CRAWLER: &str = include_str!("../../../compliance/cases/sets/TLA/canyon-crawler.mtg");

/// Reuse the prepared catalog across the counterexamples so extending the
/// accepted command-result test does not multiply its compilation cost.
pub(crate) fn assert_packet_behavior() {
    let compiler = PacketCompiler {
        compiler: CasePackCompiler::new().expect("compiler"),
        packs: RefCell::new(BTreeMap::new()),
    };
    inferno_rejects_its_controller_after_resolving_damage_and_cycling(&compiler);
    cycling_walls_reject_attack_after_the_draw_resolves(&compiler);
    mongoose_rejects_one_blocker_after_its_entry_and_typecycling_resolve(&compiler);
    starstorm_cycling_requires_three_mana_after_paying_for_x(&compiler);
    mongoose_entry_can_target_its_controller_or_a_creature(&compiler);
    assert_optional_search(&compiler, CRAWLER, "Canyon Crawler", "$swamp", "$mountain");
    assert_optional_search(&compiler, LIZARD, "Mongoose Lizard", "$mountain", "$other");
    typecycling_reveals_the_selected_card_to_both_players(&compiler);
}

fn execute(compiler: &PacketCompiler, source: &str, name: &str) -> (ExecutedFixture, usize) {
    let parsed = parse_input(source, "cycling-packet.mtg").expect("parse case");
    // Reuse the immutable pack when both the overlay and its dependencies match.
    let key = (CasePackCompiler::fixture_key(&parsed), name.to_owned());
    let mut packs = compiler.packs.borrow_mut();
    let pack = packs
        .entry(key)
        .or_insert_with(|| {
            compiler
                .compiler
                .compile_fixture_with_candidates(&parsed, &[name.to_owned()])
                .expect("Oracle catalog")
        })
        .clone();
    let input = elaborate_input(parsed, &pack).expect("elaborate case");
    let count = input.actions.len();
    let fixture = build_fixture(&input, pack).expect("fixture");
    (
        execute_fixture(fixture, &input).expect("execute case"),
        count,
    )
}

fn assert_final_rejected(result: &ExecutedFixture, count: usize) {
    assert_eq!(result.report.category, CaseCategory::Illegal);
    assert_eq!(result.report.outcomes.len(), count);
    assert!(result.report.outcomes[..count - 1].iter().all(|outcome| {
        matches!(
            outcome.result(),
            proto::ActionResult::Committed | proto::ActionResult::Suspended
        )
    }));
    assert_eq!(
        result.report.outcomes[count - 1].result(),
        proto::ActionResult::Rejected
    );
}

fn inferno_rejects_its_controller_after_resolving_damage_and_cycling(compiler: &PacketCompiler) {
    let source = INFERNO.replace(
        "  A cast $jet_walker targeting $walker;",
        "  A cast $jet_walker targeting $walker;\n  A cast $jet_self targeting A;",
    );
    let (result, count) = execute(compiler, &source, "Inferno Jet");
    assert_final_rejected(&result, count);
    // Prove this is the target restriction rather than a late timing/payment failure.
    let control = source.replace(
        "A cast $jet_self targeting A;",
        "A cast $jet_self targeting B;",
    );
    let (control, _) = execute(compiler, &control, "Inferno Jet");
    assert_eq!(control.report.category, CaseCategory::Legal);
    assert!(control.report.replay_checked);
}

fn cycling_walls_reject_attack_after_the_draw_resolves(compiler: &PacketCompiler) {
    for (name, ordinal) in [("Moaning Wall", 2), ("Shimmering Barrier", 3)] {
        let source = WALL
            .replace("\"Moaning Wall\"", &format!("\"{name}\""))
            .replace("ability printed 2", &format!("ability printed {ordinal}"));
        let source = source.trim_end().strip_suffix('}').unwrap().to_owned()
            + "  A attack [$wall] at B;\n}\n";
        let (result, count) = execute(compiler, &source, name);
        assert_final_rejected(&result, count);
        assert_eq!(
            result.report.diagnostic.as_deref(),
            Some("illegal_attacker")
        );
    }
}

fn mongoose_rejects_one_blocker_after_its_entry_and_typecycling_resolve(compiler: &PacketCompiler) {
    let source = LIZARD.replace(
        "B block [$blocker -> $attacker, $second_blocker -> $attacker];",
        "B block [$blocker -> $attacker];",
    );
    let (result, count) = execute(compiler, &source, "Mongoose Lizard");
    assert_final_rejected(&result, count);
    assert_eq!(result.report.diagnostic.as_deref(), Some("illegal_blocker"));
}

fn starstorm_cycling_requires_three_mana_after_paying_for_x(compiler: &PacketCompiler) {
    let last = "card \"Wastes\" as $a_wastes_6 { owner = A; controller = A; zone = battlefield; }";
    assert!(STORM.contains(last));
    // The empty declared pool keeps default completion from paying the cast.
    let source = STORM.replace(last, "mana A = { red: 0 };");
    let (result, count) = execute(compiler, &source, "Starstorm");
    assert_final_rejected(&result, count);
}

fn mongoose_entry_can_target_its_controller_or_a_creature(compiler: &PacketCompiler) {
    for target in ["A", "$blocker"] {
        let source = LIZARD.replace("choice 0 = $walker;", &format!("choice 0 = {target};"));
        let (result, count) = execute(compiler, &source, "Mongoose Lizard");
        assert_eq!(result.report.category, CaseCategory::Legal);
        assert_eq!(result.report.outcomes.len(), count);
        assert!(result.report.replay_checked);
    }
}

fn search_source(source: &str, choice: &str) -> String {
    let (setup, actions) = source.split_once("actions {").unwrap();
    let activation = actions
        .lines()
        .find(|line| line.contains("A activate $cycler"))
        .unwrap();
    format!("{setup}actions {{\n{activation}\n  A choose for $cycler choice 0 = {choice};\n}}\n")
}

fn assert_optional_search(
    compiler: &PacketCompiler,
    source: &str,
    name: &str,
    found: &str,
    wrong: &str,
) {
    let declined = search_source(source, "[]");
    let (result, _) = execute(compiler, &declined, name);
    assert_eq!(result.report.category, CaseCategory::Legal);
    assert!(result.report.replay_checked);
    let input = elaborate_input(
        parse_input(&declined, "declined-search.mtg").unwrap(),
        result.fixture.engine.card_pack(),
    )
    .unwrap();
    let observation = crate::observe(&result, &input).unwrap();
    let facts = crate::serialize_observation(&observation).unwrap();
    assert!(
        facts.contains(&format!("{found}.zone = A.library;")),
        "{facts}"
    );
    assert!(facts.contains("A.library.identity_epoch = 1;"), "{facts}");
    assert!(facts.contains("$cycler.zone = A.graveyard;"), "{facts}");
    assert!(facts.contains("A.cards_drawn = 0;"), "{facts}");

    let (result, count) = execute(compiler, &search_source(source, wrong), name);
    assert_final_rejected(&result, count);
    assert_eq!(
        result.report.diagnostic.as_deref(),
        Some("chosen object is not eligible")
    );
}

fn typecycling_reveals_the_selected_card_to_both_players(compiler: &PacketCompiler) {
    use vizier_magic::state::{KnowledgeMask, MagicEventKind};
    for (source, name, found) in [
        (CRAWLER, "Canyon Crawler", "$swamp"),
        (LIZARD, "Mongoose Lizard", "$mountain"),
    ] {
        let (result, _) = execute(compiler, &search_source(source, found), name);
        assert_eq!(result.report.category, CaseCategory::Legal);
        assert!(result.report.replay_checked);
        let aliases = crate::observe::live_aliases(&result.fixture.engine, &result.lineages);
        let selected = aliases[found.trim_start_matches('$')];
        let viewers = result
            .fixture
            .engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .filter_map(|event| match &event.kind {
                MagicEventKind::ObjectKnowledgeGranted { viewer, grants, .. }
                    if grants.iter().any(|grant| {
                        grant.object == selected && grant.facts == KnowledgeMask::ALL
                    }) =>
                {
                    Some(*viewer)
                }
                _ => None,
            })
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(viewers, result.fixture.players.values().copied().collect());
    }
}

#[path = "cycling_packet_catalog_tests.rs"]
mod catalog;
pub(crate) use catalog::{
    cycling_pays_exact_cost_discards_before_resolution_and_is_hand_only,
    entry_counters_target_self_or_opponent_and_food_pays_costs,
    flying_and_hexproof_apply_to_the_catalog_creatures,
    typecycling_restricts_search_and_can_fail_to_find_then_shuffle,
};
