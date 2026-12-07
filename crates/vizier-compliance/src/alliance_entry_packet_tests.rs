//! Intermediate observations and combat refusals from the canonical Oracle cards.
//!
//! Recipient impact: these cards compose existing `ZoneChange` triggers, life gain,
//! temporary source pumps and keywords. The compiler's `compiler_triggers::alliance`
//! and content's `rules_text::alliance_render` remain the shared Oracle owners.
//! Positive/negative entry proof: `foundation.effects.alliance_source_counter` /
//! `foundation.effects.alliance_near_misses`; flying refusal:
//! `foundation.combat.flying_rejects_ground_blocker`. This packet's evidence is
//! native; recipient support is unverified pending an exact integration report.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};

const CARDS: [(&str, &str, i32, i32, i32); 8] = [
    (
        "Healer of the Pride",
        include_str!("../../../compliance/cases/sets/M13/healer-of-the-pride.mtg"),
        2,
        3,
        2,
    ),
    (
        "Impassioned Orator",
        include_str!("../../../compliance/cases/sets/RNA/impassioned-orator.mtg"),
        2,
        2,
        1,
    ),
    (
        "Hinterland Sanctifier",
        include_str!("../../../compliance/cases/sets/FDN/hinterland-sanctifier.mtg"),
        1,
        2,
        1,
    ),
    (
        "Social Climber",
        include_str!("../../../compliance/cases/sets/SNC/social-climber.mtg"),
        3,
        2,
        1,
    ),
    (
        "Virulent Emissary",
        include_str!("../../../compliance/cases/sets/ECL/virulent-emissary.mtg"),
        1,
        1,
        1,
    ),
    (
        "Attended Socialite",
        include_str!("testdata/attended-socialite-probe.mtg"),
        2,
        1,
        0,
    ),
    (
        "East Wind Avatar",
        include_str!("testdata/east-wind-avatar-probe.mtg"),
        2,
        4,
        0,
    ),
    (
        "Mutant Town Musicians",
        include_str!("../../../compliance/cases/sets/TMT/mutant-town-musicians.mtg"),
        2,
        4,
        0,
    ),
];

fn session() -> impl FnMut(&str, CaseCategory) -> String {
    let names = CARDS
        .iter()
        .map(|card| card.0)
        .chain([
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
            "Dwarven Trader",
            "Ashcoat Bear",
            "Skylasher",
            "Faerie Vandal",
            "Ornithopter",
            "Memnite",
            "Ambush Viper",
            "Eager Cadet",
            "Zealous Guardian",
            "Urza's Bauble",
        ])
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards(&names).unwrap();
    let mut packs = std::collections::BTreeMap::new();
    move |source, category| {
        let parsed = parse_input(source, "alliance-entry-counterexample.mtg").unwrap();
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).unwrap())
            .clone();
        let input = elaborate_input(parsed, &pack).unwrap();
        let mut fixture = build_fixture(&input, pack).unwrap();
        fixture
            .engine
            .set_execution_mode(vizier_magic::ExecutionMode::Checked);
        let executed = execute_fixture(fixture, &input).unwrap();
        assert_eq!(executed.report.category, category, "{:?}", executed.report);
        assert_eq!(
            executed.report.outcomes.len(),
            input.actions.len(),
            "{:?}",
            executed.report
        );
        let preceding = input.actions.len() - usize::from(category == CaseCategory::Illegal);
        assert!(
            executed.report.outcomes[..preceding]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    vizier_protocol::vizier::test::compliance::v1::ActionResult::Committed
                        | vizier_protocol::vizier::test::compliance::v1::ActionResult::Suspended
                )),
            "{:?}",
            executed.report
        );
        if category == CaseCategory::Illegal {
            return String::new();
        }
        assert!(executed.report.replay_checked);
        serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
    }
}

fn assert_facts(output: &str, facts: &[String]) {
    for fact in facts {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}: {output}"
        );
    }
}

fn before(source: &str, action: &str) -> String {
    format!("{}\n}}\n", source.split_once(action).unwrap().0)
}

fn before_cast(source: &str, alias: &str) -> String {
    let alias = format!("${alias}");
    let action = source
        .lines()
        .find(|line| {
            let Some(cast) = line.trim_start().strip_prefix("A cast ") else {
                return false;
            };
            let mut words = cast.trim_end_matches(';').split_whitespace();
            words.next() == Some(alias.as_str())
                || words.skip_while(|word| *word != "as").nth(1) == Some(alias.as_str())
        })
        .unwrap_or_else(|| panic!("cast for {alias} not found in {source}"));
    before(source, action)
}

pub(crate) fn entry_filters_and_each_exact_payoff_use_the_canonical_cards() {
    let mut run = session();
    for (name, source, power, toughness, gain) in CARDS {
        // Observe the self/noncreature/opponent exclusions independently of later payoffs.
        let no_entry = before_cast(source, "entry");
        let one_entry = before_cast(source, "dual");
        let two_entries = if gain != 0 && name != "Virulent Emissary" {
            source.to_owned()
        } else if matches!(name, "Attended Socialite" | "East Wind Avatar") {
            before_cast(source, "damage")
        } else {
            before(source, "  A attack")
        };
        for (count, scenario) in [no_entry, one_entry, two_entries].into_iter().enumerate() {
            let count = i32::try_from(count).unwrap();
            let boosted_power = power + if gain == 0 { count } else { 0 };
            let boosted_toughness = toughness
                + if name == "Attended Socialite" {
                    count
                } else {
                    0
                };
            assert_facts(
                &run(&scenario, CaseCategory::Legal),
                &[
                    format!("A.life = {};", 20 + count * gain),
                    "B.life = 20;".to_owned(),
                    format!("$subject.power = {boosted_power};"),
                    format!("$subject.toughness = {boosted_toughness};"),
                    "stack.objects = [];".to_owned(),
                ],
            );
        }
    }
}

pub(crate) fn east_wind_avatar_rejects_a_ground_blocker_and_accepts_reach() {
    let mut run = session();
    let source = before_cast(CARDS[6].1, "entry");
    let source = format!(
        "{}\n A attack [$subject] at B hold;\n B block [$opponent -> $subject];\n}}\n",
        source.trim_end().strip_suffix('}').unwrap()
    );
    run(&source, CaseCategory::Illegal);
    let reach = source.replace(
        "\"Ashcoat Bear\" as $opponent",
        "\"Skylasher\" as $opponent",
    );
    assert_facts(
        &run(&reach, CaseCategory::Legal),
        &[
            "$subject.zone = battlefield;".to_owned(),
            "$subject.tapped = false;".to_owned(),
            "$opponent.zone = B.graveyard;".to_owned(),
            "B.life = 20;".to_owned(),
        ],
    );
}
