//! These cards compose existing mana-payment, continuous-effect, draw/discard,
//! and graveyard token activation owners. No production representation changes.
//! Canonical set cases prove combat and token creation; the tests below cover
//! payment refusal, initial keywords, isolation, resolution, choice and cleanup.
//! Recipient support is unverified on this pre-cutover base.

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
const WIND: &str = source!("CSP/adarkar-windform");
const GRIFFIN: &str = source!("CSP/boreal-griffin");
const RAPTOR: &str = source!("CSP/frost-raptor");
const HAWK: &str = source!("KHM/pilfering-hawk");
const VALKYRIE: &str = source!("KHM/hailstorm-valkyrie");
const GUIDE: &str = source!("ECL/stoic-grove-guide");
const RIVETEERS: &str = source!("SNC/riveteers-initiate");
const BROKERS: &str = source!("SNC/brokers-initiate");

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn run(source: &str, legal: bool) -> ExecutedFixture {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Adarkar Windform",
            "Boreal Griffin",
            "Frost Raptor",
            "Pilfering Hawk",
            "Hailstorm Valkyrie",
            "Stoic Grove-Guide",
            "Riveteers Initiate",
            "Brokers Initiate",
            "Lightning Bolt",
            "Island",
            "Forest",
            "Swamp",
            "Mountain",
            "Plains",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "snow-hybrid-review.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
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
    if legal {
        assert_eq!(
            result.report.outcomes.len(),
            input.actions.len(),
            "{:?}",
            result.report
        );
    }
    let successful = result.report.outcomes.len() - usize::from(!legal);
    assert!(
        result.report.outcomes[..successful]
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
    result
}

fn facts(result: &ExecutedFixture, source: &str, expected: &[&str]) {
    let parsed = parse_input(source, "snow-hybrid-review.mtg").unwrap();
    let input = elaborate_input(parsed, result.fixture.engine.card_pack()).unwrap();
    let output = serialize_observation(&observe(result, &input).unwrap()).unwrap();
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

fn keyword(result: &ExecutedFixture, alias: &str, name: &str, expected: bool) {
    let id = result
        .fixture
        .engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for(name)
        .unwrap();
    let value = result
        .fixture
        .engine
        .current_characteristics(result.fixture.objects[alias])
        .unwrap();
    assert_eq!(value.keywords.contains(&id), expected, "{alias}: {name}");
}

fn stats(result: &ExecutedFixture, alias: &str, power: i64, toughness: i64) {
    let value = result
        .fixture
        .engine
        .current_characteristics(result.fixture.objects[alias])
        .unwrap();
    assert_eq!(value.power, Some(power.into()), "{alias}");
    assert_eq!(value.toughness, Some(toughness.into()), "{alias}");
}

fn ending(source: &str) -> String {
    source
        .replace(
            "phase = precombat_main; step = none",
            "phase = ending; step = end",
        )
        .replace(
            "state {",
            "state { card \"Island\" as $next_draw { owner = B; zone = library; }",
        )
}

pub(crate) fn snow_costs_require_enough_snow_mana_and_preserve_intrinsic_flying() {
    for (source, alias, activation) in [
        (
            WIND,
            "windform",
            "A activate $windform ability printed 2 targeting $target;",
        ),
        (GRIFFIN, "griffin", "A activate $griffin ability printed 2;"),
        (RAPTOR, "raptor", "A activate $raptor ability printed 2;"),
        (
            HAWK,
            "hawk",
            "A activate $hawk ability printed 2; A choose for $hawk choice 0 = $drawn;",
        ),
        (
            VALKYRIE,
            "valkyrie",
            "A activate $valkyrie ability printed 2;",
        ),
    ] {
        keyword(
            &run(&actions(source, "A pass priority;"), true),
            alias,
            "Flying",
            true,
        );
        let ordinary = source
            .replace("supertypes = [basic, snow]", "supertypes = [basic]")
            .replace("Snow-Covered Island", "Island")
            .replace("Snow-Covered Swamp", "Swamp")
            .replace("Snow-Covered Plains", "Plains");
        run(&actions(&ordinary, activation), false);
    }
    for (source, activation) in [
        (RAPTOR, "A activate $raptor ability printed 2;"),
        (VALKYRIE, "A activate $valkyrie ability printed 2;"),
    ] {
        let one_snow = source.replace(
            "as $snow_two { owner = A; controller = A; zone = battlefield; }",
            "as $snow_two { owner = A; controller = A; zone = battlefield; tapped = true; }",
        );
        run(&actions(&one_snow, activation), false);
    }
    let no_generic = WIND.replace("blue: 1", "blue: 0");
    run(
        &actions(
            &no_generic,
            "A activate $windform ability printed 2 targeting $target;",
        ),
        false,
    );
}

pub(crate) fn temporary_keywords_are_isolated_and_expire() {
    for (source, alias, card, ability, granted) in [
        (GRIFFIN, "griffin", "Boreal Griffin", 2, "First strike"),
        (RAPTOR, "raptor", "Frost Raptor", 2, "Shroud"),
        (RIVETEERS, "initiate", "Riveteers Initiate", 1, "Deathtouch"),
    ] {
        let source = source.replace("state {", &format!(
            "state {{ card \"{card}\" as $other {{ owner = A; controller = A; zone = battlefield; }}"));
        keyword(
            &run(&actions(&source, "A pass priority;"), true),
            alias,
            granted,
            false,
        );
        let activation = format!("A activate ${alias} ability printed {ability};");
        let active = run(&actions(&source, &activation), true);
        keyword(&active, alias, granted, true);
        keyword(&active, "other", granted, false);
        let expired = run(
            &actions(
                &ending(&source),
                &format!("{activation} A pass priority; B pass priority;"),
            ),
            true,
        );
        facts(&expired, &ending(&source), &["turn.number = 3;"]);
        keyword(&expired, alias, granted, false);
        if alias != "initiate" {
            keyword(&expired, alias, "Flying", true);
        }
    }
    let active = run(
        &actions(
            WIND,
            "A activate $windform ability printed 2 targeting $target;",
        ),
        true,
    );
    keyword(&active, "target", "Flying", false);
    keyword(&active, "windform", "Flying", true);
    let expired = run(
        &actions(
            &ending(WIND),
            "A activate $windform ability printed 2 targeting $target; A pass priority; B pass priority;",
        ),
        true,
    );
    keyword(&expired, "target", "Flying", true);
    let own = run(
        &actions(
            WIND,
            "A activate $windform ability printed 2 targeting $windform;",
        ),
        true,
    );
    keyword(&own, "windform", "Flying", false);
}

pub(crate) fn pumps_repeat_but_base_setting_does_not_add_and_both_expire() {
    for (source, alias, card, ability, extra_mana, pumped, base) in [
        (
            VALKYRIE,
            "valkyrie",
            "Hailstorm Valkyrie",
            2,
            "black: 0",
            (6, 6),
            (2, 2),
        ),
        (
            BROKERS,
            "initiate",
            "Brokers Initiate",
            1,
            "green: 5",
            (5, 5),
            (0, 4),
        ),
    ] {
        let source = source.replace("state {", &format!(
            "state {{ card \"{card}\" as $other {{ owner = A; controller = A; zone = battlefield; }}"));
        let source = if alias == "valkyrie" {
            source.replace("state {", "state { card \"Snow-Covered Island\" as $extra_one { owner = A; controller = A; zone = battlefield; } card \"Snow-Covered Island\" as $extra_two { owner = A; controller = A; zone = battlefield; }")
        } else {
            source.replace(extra_mana, "green: 10")
        };
        let activation = format!(
            "A activate ${alias} ability printed {ability}; A activate ${alias} ability printed {ability};"
        );
        let active = run(&actions(&source, &activation), true);
        stats(&active, alias, pumped.0, pumped.1);
        stats(&active, "other", base.0, base.1);
        if alias == "valkyrie" {
            keyword(&active, alias, "Trample", true);
            keyword(&active, alias, "Flying", true);
        }
        let expired = run(
            &actions(
                &ending(&source),
                &format!("{activation} A pass priority; B pass priority;"),
            ),
            true,
        );
        stats(&expired, alias, base.0, base.1);
    }
}

pub(crate) fn hybrid_costs_accept_each_color_and_reject_neither() {
    for (source, from, first, second, wrong, activation) in [
        (
            GUIDE,
            "green: 2",
            "black: 2",
            "green: 2",
            "red: 2",
            "A activate $guide ability printed 1;",
        ),
        (
            RIVETEERS,
            "red: 1, green: 1",
            "black: 2",
            "green: 2",
            "red: 2",
            "A activate $initiate ability printed 1;",
        ),
        (
            BROKERS,
            "green: 5",
            "green: 5",
            "blue: 5",
            "red: 5",
            "A activate $initiate ability printed 1;",
        ),
    ] {
        run(&actions(&source.replace(from, first), activation), true);
        run(&actions(&source.replace(from, second), activation), true);
        run(&actions(&source.replace(from, wrong), activation), false);
    }
}

pub(crate) fn graveyard_token_activation_requires_sorcery_timing_and_exiles_as_cost() {
    for source in [
        GUIDE.replace("zone = A.graveyard", "zone = battlefield; controller = A"),
        GUIDE.replace(
            "phase = precombat_main; step = none",
            "phase = ending; step = end",
        ),
        GUIDE.replace("active = A", "active = B").replace(
            "started_with = A; passed = []",
            "started_with = B; passed = [B]",
        ),
    ] {
        run(
            &actions(&source, "A activate $guide ability printed 1;"),
            false,
        );
    }
    let stacked = GUIDE.replace(
        "state {",
        "state { card \"Island\" as $draw { owner = A; zone = library; }",
    );
    // A zero-cost instant keeps a stack object in flight at the activation boundary.
    let stacked = stacked.replace("state {", "definitions { card @probe { name = \"Generic Timing Probe\"; types = [instant]; oracle_text = \"Draw a card.\"; } } state {");
    run(
        &actions(
            &stacked,
            "A cast @probe as $probe hold; A activate $guide ability printed 1;",
        ),
        false,
    );
    let twice = GUIDE.replace("green: 2", "green: 4");
    run(
        &actions(
            &twice,
            "A activate $guide ability printed 1; A activate $guide ability printed 1;",
        ),
        false,
    );
}

pub(crate) fn hawk_draws_before_discard_and_requires_a_ready_untapped_source() {
    let keep = HAWK.replace(
        "state {",
        "state { card \"Island\" as $old { owner = A; zone = hand; }",
    );
    let result = run(
        &actions(
            &keep,
            "A activate $hawk ability printed 2; checkpoint; A choose for $hawk choice 0 = $old;",
        ),
        true,
    );
    facts(
        &result,
        &keep,
        &[
            "$drawn.zone = A.hand;",
            "$old.zone = A.graveyard;",
            "$hawk.tapped = true;",
        ],
    );
    run(
        &actions(
            &HAWK.replace(
                "controlled_since = before_current_turn;",
                "controlled_since = 2;",
            ),
            "A activate $hawk ability printed 2; A choose for $hawk choice 0 = $drawn;",
        ),
        false,
    );
    run(
        &actions(
            &HAWK.replace("as $hawk {", "as $hawk { tapped = true;"),
            "A activate $hawk ability printed 2; A choose for $hawk choice 0 = $drawn;",
        ),
        false,
    );
    let twice = HAWK.replace(
        "state {",
        "state { card \"Snow-Covered Island\" as $extra { owner = A; controller = A; zone = battlefield; }",
    );
    run(
        &actions(
            &twice,
            "A activate $hawk ability printed 2; A choose for $hawk choice 0 = $drawn; A activate $hawk ability printed 2; A choose for $hawk choice 0 = $drawn;",
        ),
        false,
    );
}
