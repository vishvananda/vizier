//! Exact Oracle compositions reuse the existing madness and effect owners.
//! Native evidence below does not establish `PlayerView` admission; recipient
//! support is unverified without a source-bound unified integration report.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use std::fmt::Write;
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const PURIFICATION: &str =
    include_str!("../../../compliance/cases/sets/TOR/frantic-purification.mtg");
const WITHERING: &str = include_str!("../../../compliance/cases/sets/TSP/dark-withering.mtg");
const WITHERING_COLOR_REVIEW: &str = include_str!("testdata/dark-withering-legacy-review.mtg");
const MONGREL: &str = include_str!("../../../compliance/cases/sets/MH2/hell-mongrel.mtg");
const RAGE: &str = include_str!("../../../compliance/cases/sets/SOI/senseless-rage.mtg");
const WIND: &str = include_str!("../../../compliance/cases/sets/SOI/just-the-wind.mtg");
const DISTEMPER: &str =
    include_str!("../../../compliance/cases/sets/EMN/distemper-of-the-blood.mtg");
const GORGERS: &str = include_str!("../../../compliance/cases/sets/EMN/insatiable-gorgers.mtg");
const ROOTWALLA: &str = include_str!("../../../compliance/cases/sets/MH2/blazing-rootwalla.mtg");

fn actions(source: &str) -> &str {
    source
        .split_once("actions {")
        .unwrap()
        .1
        .trim()
        .strip_suffix('}')
        .unwrap()
        .trim()
}

fn session(names: &[&str]) -> impl FnMut(&str, &str, bool) -> String {
    let names = names
        .iter()
        .copied()
        .chain([
            "Raven's Crime",
            "Cinderhaze Wretch",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards(&names).unwrap();
    let mut packs = std::collections::BTreeMap::new();
    move |source, actions, legal| {
        let header = source.split_once("actions {").unwrap().0;
        let source = format!("{header}actions {{ {actions} }}");
        let parsed = parse_input(&source, "madness-card-counterexample.mtg").unwrap();
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).unwrap())
            .clone();
        let trample = pack
            .catalog()
            .registries
            .keywords
            .id_for("Trample")
            .unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input)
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
        let (last, prior) = result.report.outcomes.split_last().unwrap();
        assert!(prior.iter().all(|outcome| matches!(
            outcome.result(),
            ActionResult::Committed | ActionResult::Suspended
        )));
        if legal {
            assert!(matches!(
                last.result(),
                ActionResult::Committed | ActionResult::Suspended
            ));
        } else {
            assert_eq!(last.result(), ActionResult::Rejected);
        }
        if legal {
            assert!(result.report.replay_checked);
        }
        let mut output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
        let aliases = crate::observe::live_aliases(&result.fixture.engine, &result.lineages);
        if let Some(subject) = aliases.get("subject") {
            let current = result
                .fixture
                .engine
                .current_characteristics(*subject)
                .unwrap();
            writeln!(
                output,
                "\nsubject_has_trample = {};",
                current.keywords.contains(&trample)
            )
            .unwrap();
        }
        output
    }
}

fn fact(output: &str, expected: &str) {
    assert!(
        output.lines().any(|line| line == expected),
        "missing {expected}\n{output}"
    );
}

fn discard(alias: &str) -> String {
    format!("A cast $source targeting A; A choose for $source choice 0 = ${alias};")
}

fn offer(alias: &str) -> String {
    format!("{} A pass priority; B pass priority;", discard(alias))
}

fn cast(alias: &str, target: Option<&str>) -> String {
    let target = target.map_or_else(String::new, |target| {
        format!("A choose for ${alias} choice 0 = ${target};")
    });
    format!(
        "{} A choose for ${alias} choice 0 = ${alias}; {target} A pass priority; B pass priority;",
        offer(alias)
    )
}

pub(crate) fn madness_discard_exiles_and_decline_returns_each_card_to_graveyard() {
    let mut run = session(&[
        "Frantic Purification",
        "Dark Withering",
        "Hell Mongrel",
        "Senseless Rage",
        "Just the Wind",
        "Distemper of the Blood",
        "Insatiable Gorgers",
        "Blazing Rootwalla",
    ]);
    for (source, alias) in [
        (PURIFICATION, "purification"),
        (WITHERING, "withering"),
        (MONGREL, "mongrel"),
        (RAGE, "rage"),
        (WIND, "wind"),
        (DISTEMPER, "distemper"),
        (GORGERS, "mad"),
        (ROOTWALLA, "root"),
    ] {
        fact(
            &run(source, &discard(alias), true),
            &format!("${alias}.zone = exile;"),
        );
        let decline = format!(
            "{} A choose for ${alias} choice 0 = []; A pass priority;",
            offer(alias)
        );
        fact(
            &run(source, &decline, true),
            &format!("${alias}.zone = A.graveyard;"),
        );
    }
}

pub(crate) fn madness_targeted_spells_enforce_types_colors_and_aura_departure() {
    let mut run = session(&[
        "Frantic Purification",
        "Dark Withering",
        "Senseless Rage",
        "Just the Wind",
        "Distemper of the Blood",
    ]);
    for (source, alias, target) in [
        (PURIFICATION, "purification", "other"),
        (WITHERING, "withering", "black"),
        (RAGE, "rage", "source"),
        (WIND, "wind", "source"),
        (DISTEMPER, "distemper", "source"),
    ] {
        let attempt = format!(
            "{} A choose for ${alias} choice 0 = ${alias}; A choose for ${alias} choice 0 = ${target};",
            offer(alias)
        );
        run(source, &attempt, false);
    }
    // An artifact creature and a colorless creature remain nonblack.
    for colors in ["colors = [];", "colors = [green, white];"] {
        let source = WITHERING_COLOR_REVIEW.replace(
            "colors = [green]; types = [creature];",
            &format!("{colors} types = [artifact, creature];"),
        );
        fact(
            &run(&source, actions(WITHERING_COLOR_REVIEW), true),
            "$nonblack.zone = B.graveyard;",
        );
    }
    let multicolor =
        WITHERING_COLOR_REVIEW.replace("colors = [black];", "colors = [black, green];");
    let attempt = format!(
        "{} A choose for $withering choice 0 = $withering; A choose for $withering choice 0 = $black;",
        offer("withering").replace(
            "A cast $source targeting A;",
            "A activate $source ability printed 1 targeting A;"
        )
    );
    run(&multicolor, &attempt, false);
    let source = RAGE.replace(
        "state {",
        "state { card \"Frantic Purification\" as $remove { owner = A; zone = hand; };",
    );
    let source = source.replace("red: 2, black: 1", "red: 2, black: 1, white: 3");
    let attached = run(&source, actions(RAGE), true);
    fact(&attached, "$subject.power = 4;");
    fact(&attached, "$other.power = 2;");
    let departed = format!("{} A cast $remove targeting $rage;", actions(RAGE));
    let output = run(&source, &departed, true);
    fact(&output, "$subject.power = 2;");
    fact(&output, "$subject.toughness = 3;");
    fact(&output, "$rage.zone = A.graveyard;");
    fact(&run(WIND, actions(WIND), true), "$target.zone = A.hand;");
}

pub(crate) fn madness_pumps_repeat_expire_and_once_limit_resets_per_instance() {
    let mut run = session(&[
        "Hell Mongrel",
        "Blazing Rootwalla",
        "Distemper of the Blood",
    ]);
    let source = MONGREL.replace(
        "state {",
        "state { card \"Urza's Bauble\" as $second { owner = A; zone = hand; }",
    );
    let twice = format!(
        "{} A activate $mongrel ability printed 1 choosing {{ discard = $second; }};",
        actions(MONGREL)
    );
    let output = run(&source, &twice, true);
    fact(&output, "$mongrel.power = 6;");
    fact(&output, "$mongrel.toughness = 5;");
    let ending = source.replace("state {", "state { turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; } priority { holder = A; started_with = A; passed = []; }");
    let ending = ending.replace(
        "card \"Raven's Crime\" as $source { owner = A; zone = hand; }",
        "card \"Cinderhaze Wretch\" as $source { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }",
    );
    let end_actions = twice.replace(
        "A cast $source targeting A;",
        "A activate $source ability printed 1 targeting A;",
    );
    let output = run(
        &ending,
        &format!("{end_actions} checkpoint; A pass priority; B pass priority;"),
        true,
    );
    fact(&output, "$mongrel.power = 4;");
    fact(&output, "$mongrel.toughness = 3;");
    let prefix = actions(ROOTWALLA)
        .rsplit_once("A activate $root ability printed 1;")
        .unwrap()
        .0;
    let output = run(ROOTWALLA, actions(ROOTWALLA), false);
    fact(&output, "$root.power = 3;");
    fact(&output, "$root.toughness = 1;");
    let zero = ROOTWALLA.replace("red: 2, black: 1", "red: 0, black: 1");
    fact(
        &run(&zero, &cast("root", None), true),
        "$root.zone = battlefield;",
    );
    let independent = ROOTWALLA.replace("state {", "state { card \"Blazing Rootwalla\" as $other { owner = A; controller = A; zone = battlefield; } card \"Island\" as $draw_b { owner = B; zone = library; } card \"Mountain\" as $land { owner = A; controller = A; zone = battlefield; }")
        .replace("red: 2, black: 1", "red: 4, black: 1");
    let first = format!("{prefix} A activate $other ability printed 1;");
    let output = run(&independent, &first, true);
    fact(&output, "$root.power = 3;");
    fact(&output, "$other.power = 3;");
    let ending = independent.replace("state {", "state { turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; } priority { holder = A; started_with = A; passed = []; }");
    let ending = ending.replace(
        "card \"Raven's Crime\" as $source { owner = A; zone = hand; }",
        "card \"Cinderhaze Wretch\" as $source { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }",
    );
    let end_first = first.replace(
        "A cast $source targeting A;",
        "A activate $source ability printed 1 targeting A;",
    );
    let next_turn = format!(
        "{end_first} checkpoint; A pass priority; B pass priority; B pass priority; A activate $root ability printed 1;"
    );
    let output = run(&ending, &next_turn, true);
    fact(&output, "$root.power = 3;");
    fact(&output, "$other.power = 1;");
    fact(
        &run(DISTEMPER, &cast("distemper", Some("subject")), true),
        "subject_has_trample = true;",
    );
    let ending = DISTEMPER.replace("state {", "state { turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; } priority { holder = A; started_with = A; passed = []; }");
    let ending = ending.replace(
        "card \"Raven's Crime\" as $source { owner = A; zone = hand; }",
        "card \"Cinderhaze Wretch\" as $source { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }",
    );
    let end_cast = cast("distemper", Some("subject")).replace(
        "A cast $source targeting A;",
        "A activate $source ability printed 1 targeting A;",
    );
    let output = run(
        &ending,
        &format!("{end_cast} checkpoint; A pass priority; B pass priority;"),
        true,
    );
    fact(&output, "$subject.power = 2;");
    fact(&output, "$subject.toughness = 2;");
    fact(&output, "subject_has_trample = false;");
}

pub(crate) fn madness_gorgers_attack_only_when_able_and_sorcery_casts_on_opponents_turn() {
    let mut run = session(&[
        "Insatiable Gorgers",
        "Distemper of the Blood",
        "Senseless Rage",
    ]);
    let output = run(GORGERS, actions(GORGERS), false);
    fact(&output, "$mad.zone = battlefield;");
    fact(&output, "$mad.power = 5;");
    let allowed = actions(GORGERS).replace(
        "A attack [] at B hold;",
        "A attack [$attacker] at B hold; B block [];",
    );
    fact(&run(GORGERS, &allowed, true), "B.life = 15;");
    let tapped = GORGERS.replace("as $attacker { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }", "as $attacker { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; tapped = true; }");
    run(&tapped, actions(GORGERS), true);
    let premature = actions(GORGERS).replace("A attack []", "A attack [$attacker, $mad]");
    run(GORGERS, &premature, false);
    for (source, alias, target) in [
        (DISTEMPER, "distemper", "subject"),
        (RAGE, "rage", "subject"),
    ] {
        let opponent_turn = source.replace("state {", "state { turn { number = 2; active = B; phase = precombat_main; step = none; upcoming = [A, B]; } priority { holder = B; started_with = B; passed = []; } mana B = { colorless: 1 };");
        let opponent_turn = opponent_turn.replace(
            "card \"Raven's Crime\" as $source { owner = A; zone = hand; }",
            "card \"Cinderhaze Wretch\" as $source { owner = B; controller = B; zone = battlefield; controlled_since = before_current_turn; }",
        );
        let opponent_actions = cast(alias, Some(target))
            .replacen(
                "A cast $source targeting A;",
                "B activate $source ability printed 1 targeting A;",
                1,
            )
            // The active player receives priority after each cast (CR 117.3b).
            .replace(
                "A pass priority; B pass priority;",
                "B pass priority; A pass priority;",
            );
        run(&opponent_turn, &opponent_actions, true);
        run(
            &opponent_turn,
            &format!("B pass priority; A cast ${alias} targeting ${target};"),
            false,
        );
    }
}
