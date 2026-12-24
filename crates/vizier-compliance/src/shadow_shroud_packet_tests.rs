//! Recipient review: these cards compose existing Oracle compiler, continuous
//! characteristics, targeting, combat, snow payment, Sneak and library owners.
//! No representation or continuation changes. The assigned set cases and the
//! counterexamples below cover positive/negative native behavior and replay.
//! `PlayerView` admission at initial, payment, choice, zone-change and resolution
//! boundaries remains unverified without a source-bound unified integration report.

use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_magic::state::MagicEventKind;
use vizier_protocol::vizier::test::compliance::v1::{ActionResult, ComplianceInput};

macro_rules! case {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}
const DAUTHI: &str = case!("TMP/dauthi-mercenary");
const SOLTARI: &str = case!("TMP/soltari-crusader");
const IMMUNITY: &str = case!("MMQ/diplomatic-immunity");
const BLURRED: &str = case!("INV/blurred-mongoose");
const NIMBLE: &str = case!("ODY/nimble-mongoose");
const TECHNIQUE: &str = case!("TMT/splinter-s-technique");
const GOLEM: &str = case!("MH1/icehide-golem");
const GHOUL: &str = case!("CSP/gutless-ghoul");

fn compiler() -> CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER
        .get_or_init(|| {
            CasePackCompiler::for_named_cards(&[
                "Dauthi Mercenary",
                "Soltari Crusader",
                "Diplomatic Immunity",
                "Blurred Mongoose",
                "Nimble Mongoose",
                "Splinter's Technique",
                "Welding Jar",
                "Icehide Golem",
                "Gutless Ghoul",
                "Plains",
                "Island",
                "Swamp",
                "Mountain",
                "Forest",
            ])
            .unwrap()
        })
        .clone()
}

fn actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{ {actions} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn execute(source: &str, legal: bool) -> (ExecutedFixture, ComplianceInput) {
    let parsed = parse_input(source, "shadow-shroud-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{source}\n{:?}",
        result.report
    );
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    let prior = result.report.outcomes.len() - 1;
    assert!(
        result.report.outcomes[..prior]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                ActionResult::Committed | ActionResult::Suspended
            )),
        "{:?}",
        result.report
    );
    assert_eq!(
        result.report.outcomes[prior].result(),
        if legal {
            ActionResult::Committed
        } else {
            ActionResult::Rejected
        }
    );
    if legal {
        assert!(result.report.replay_checked);
    }
    (result, input)
}

fn run(source: &str, legal: bool) -> String {
    let (result, input) = execute(source, legal);
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn fact(output: &str, expected: &str) {
    assert!(
        output.lines().any(|line| line == expected),
        "missing {expected}: {output}"
    );
}

pub(crate) fn pumps_repeat_require_their_color_and_expire() {
    for (source, alias, color, other) in [
        (DAUTHI, "mercenary", "black", "white"),
        (SOLTARI, "crusader", "white", "black"),
    ] {
        let activation = format!("A activate ${alias} ability printed 2;");
        let source = source
            .replace("colorless: 1", "colorless: 2")
            .replace(&format!("{color}: 1"), &format!("{color}: 2"));
        let twice = format!("{activation} {activation}");
        let output = run(&actions(&source, &twice), true);
        fact(&output, &format!("${alias}.power = 4;"));
        fact(&output, &format!("${alias}.toughness = 1;"));
        fact(
            &run(&actions(&source, &format!("{twice} {activation}")), false),
            &format!("${alias}.power = 4;"),
        );
        run(
            &actions(
                &source.replace(&format!("{color}: 2"), &format!("{other}: 2")),
                &activation,
            ),
            false,
        );
        let ending = source.replace("state {", "state { turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }");
        let output = run(
            &actions(
                &ending,
                &format!("{twice} checkpoint; A pass priority; B pass priority;"),
            ),
            true,
        );
        fact(&output, &format!("${alias}.power = 2;"));
        fact(&output, &format!("${alias}.toughness = 1;"));
    }
}

pub(crate) fn shadow_restricts_both_attacking_and_blocking() {
    for (source, alias) in [(DAUTHI, "mercenary"), (SOLTARI, "crusader")] {
        let source = source.replace("state {", "definitions { card @body { name = \"Generic Shadow Combat Partner\"; types = [creature]; power = 0; toughness = 5; } } state { card @body as $body { owner = B; controller = B; zone = battlefield; controlled_since = before_current_turn; }");
        let block = format!("A attack [${alias}] at B hold; B block [$body -> ${alias}];");
        run(&actions(&source, &block), false);
        let shadow = source.replace("power = 0;", "abilities { keyword shadow; } power = 0;");
        run(&actions(&shadow, &block), true);
        let defend = source
            .replace("owner = A; controller = A;", "owner = B; controller = B;")
            .replace(
                "card @body as $body { owner = B; controller = B;",
                "card @body as $body { owner = A; controller = A;",
            );
        let block = format!("A attack [$body] at B hold; B block [${alias} -> $body];");
        run(&actions(&defend, &block), false);
        run(
            &actions(
                &defend.replace("power = 0;", "abilities { keyword shadow; } power = 0;"),
                &block,
            ),
            true,
        );
    }
}

pub(crate) fn immunity_shrouds_itself_and_only_the_enchanted_creature() {
    let source = IMMUNITY
        .replace("mana A = { colorless: 1, blue: 1 }", "mana A = { colorless: 4, blue: 1, white: 1, black: 2, green: 1 }")
        .replace("mana B = { colorless: 1, black: 2 }", "mana B = { colorless: 1, black: 2, white: 1 }")
        .replace("state {", "state { card \"Rod of Ruin\" as $pinger { owner = A; zone = battlefield; } card \"Grizzly Bears\" as $other { owner = A; zone = battlefield; }");
    let setup = "A cast \"Diplomatic Immunity\" as $immunity targeting $target;";
    for player in ["A", "B"] {
        let priority = if player == "B" {
            "A pass priority;"
        } else {
            ""
        };
        for (spell, target) in [("Murder", "target"), ("Disenchant", "immunity")] {
            run(
                &actions(
                    &source,
                    &format!(
                        "{setup} {priority} {player} cast {spell:?} as $remove targeting ${target};"
                    ),
                ),
                false,
            );
        }
    }
    run(
        &actions(
            &source,
            &format!("{setup} A activate $pinger ability printed 1 targeting $target;"),
        ),
        false,
    );
    let output = run(
        &actions(
            &source,
            &format!("{setup} A cast \"Murder\" as $remove targeting $other;"),
        ),
        true,
    );
    fact(&output, "$other.zone = A.graveyard;");
    fact(&output, "$target.zone = battlefield;");
    let output = run(
        &actions(
            &source,
            &format!(
                "{setup} A cast \"Tranquility\" as $sweep; A cast \"Murder\" as $remove targeting $target;"
            ),
        ),
        true,
    );
    fact(&output, "$immunity.zone = A.graveyard;");
    fact(&output, "$target.zone = A.graveyard;");
    run(
        &actions(
            &source.replace(
                "card \"Grizzly Bears\" as $target",
                "card \"Rod of Ruin\" as $target",
            ),
            setup,
        ),
        false,
    );
}

pub(crate) fn mongooses_shroud_rejects_both_players_and_abilities() {
    for source in [BLURRED, NIMBLE] {
        let (source, setup) = if source == BLURRED {
            (
                source
                    .replace(
                        "mana A = { colorless: 1, green: 1 }",
                        "mana A = { colorless: 4, green: 1, black: 2 }",
                    )
                    .replace(
                        "mana B = { blue: 2 }",
                        "mana B = { colorless: 1, black: 2 }",
                    ),
                "A cast $mongoose;",
            )
        } else {
            (source.replace("state {", "state { mana A = { colorless: 3, black: 2 }; mana B = { colorless: 1, black: 2 };"), "")
        };
        let source = source.replace(
            "state {",
            "state { card \"Rod of Ruin\" as $pinger { owner = A; zone = battlefield; }",
        );
        for player in ["A", "B"] {
            let priority = if player == "B" {
                "A pass priority;"
            } else {
                ""
            };
            run(
                &actions(
                    &source,
                    &format!(
                        "{setup} {priority} {player} cast \"Murder\" as $remove targeting $mongoose;"
                    ),
                ),
                false,
            );
        }
        run(
            &actions(
                &source,
                &format!("{setup} A activate $pinger ability printed 1 targeting $mongoose;"),
            ),
            false,
        );
    }
    let output = run(BLURRED, true);
    fact(&output, "$mongoose.zone = battlefield;");
    fact(&output, "$counter.zone = B.graveyard;");
}

pub(crate) fn threshold_tracks_controller_graveyard_and_turns_off() {
    let output = run(NIMBLE, true);
    fact(&output, "$mongoose.power = 3;");
    fact(&output, "$mongoose.toughness = 3;");
    let six = NIMBLE.replace(
        "  card \"Chaplain's Blessing\" as $yard7 { owner = A; zone = graveyard; }",
        "",
    );
    let output = run(&six, true);
    fact(&output, "$mongoose.power = 1;");
    fact(&output, "$mongoose.toughness = 1;");
    let output = run(
        &NIMBLE.replace(
            "owner = A; zone = graveyard;",
            "owner = B; zone = graveyard;",
        ),
        true,
    );
    fact(&output, "$mongoose.power = 1;");
    let exile = NIMBLE.replace(
        "state {",
        "state { card \"Tormod's Crypt\" as $exile { owner = A; zone = battlefield; }",
    );
    let output = run(
        &actions(&exile, "A activate $exile ability printed 1 targeting A;"),
        true,
    );
    fact(&output, "$yard7.zone = exile;");
    fact(&output, "$mongoose.power = 1;");
    fact(&output, "$mongoose.toughness = 1;");
}

pub(crate) fn snow_cost_requires_snow_provenance() {
    let output = run(GOLEM, true);
    fact(&output, "$source.tapped = true;");
    fact(&output, "$golem.zone = battlefield;");
    run(&GOLEM.replace("\"Snow-Covered Swamp\"", "\"Swamp\""), false);
    run(
        &GOLEM
            .replace("zone = battlefield;", "zone = graveyard;")
            .replace("black: 0", "black: 1"),
        false,
    );
}

pub(crate) fn ghoul_costs_are_paid_before_resolution_and_allow_self_sacrifice() {
    let source = GHOUL.replace("colorless: 1", "colorless: 2");
    let output = run(
        &actions(
            &source,
            "A activate $ghoul ability printed 1 choosing { sacrifice = $fodder; }; A activate $ghoul ability printed 1 choosing { sacrifice = $ghoul; };",
        ),
        true,
    );
    fact(&output, "A.life = 24;");
    fact(&output, "$ghoul.zone = A.graveyard;");
    let output = run(
        &actions(
            GHOUL,
            "A activate $ghoul ability printed 1 hold choosing { sacrifice = $ghoul; };",
        ),
        true,
    );
    fact(&output, "A.life = 20;");
    fact(&output, "$ghoul.zone = A.graveyard;");
    run(&GHOUL.replace("colorless: 1", "colorless: 0"), false);
    run(
        &GHOUL.replace(
            "card \"Dwarven Trader\" as $fodder { owner = A; controller = A;",
            "card \"Dwarven Trader\" as $fodder { owner = B; controller = B;",
        ),
        false,
    );
    run(
        &GHOUL.replace(
            "card \"Dwarven Trader\" as $fodder",
            "card \"Urza's Bauble\" as $fodder",
        ),
        false,
    );
    let output = run(
        &actions(
            &source,
            "A activate $ghoul ability printed 1 choosing { sacrifice = $fodder; }; A activate $ghoul ability printed 1 choosing { sacrifice = $fodder; };",
        ),
        false,
    );
    fact(&output, "A.life = 22;");
}

pub(crate) fn sneak_restricts_time_attacker_payment_and_allows_normal_casting() {
    let cast = "A cast $technique choosing { mode_group 1 = [mode 2]; sacrifice = $attacker; };";
    run(&actions(TECHNIQUE, cast), false);
    run(
        &actions(
            TECHNIQUE,
            &format!("A attack [$attacker] at B hold; {cast}"),
        ),
        false,
    );
    let white = TECHNIQUE.replace(
        "card \"Swamp\" as $a_swamp_1",
        "card \"Plains\" as $a_swamp_1",
    );
    assert_ne!(white, TECHNIQUE);
    run(
        &actions(
            &white,
            &format!("A attack [$attacker] at B hold; B block []; {cast}"),
        ),
        false,
    );
    let blocked = TECHNIQUE.replace(
        "state {",
        "state { card \"Staunch Shieldmate\" as $blocker { owner = B; controller = B; zone = battlefield; }",
    );
    run(
        &actions(
            &blocked,
            &format!("A attack [$attacker] at B hold; B block [$blocker -> $attacker]; {cast}"),
        ),
        false,
    );
    let output = run(TECHNIQUE, true);
    fact(&output, "$attacker.zone = A.hand;");
    fact(&output, "$found.zone = A.hand;");
    let normal = TECHNIQUE.replace(
        "state {",
        "state {\n  card \"Wastes\" as $a_wastes_2 { owner = A; controller = A; zone = battlefield; }\n  card \"Wastes\" as $a_wastes_3 { owner = A; controller = A; zone = battlefield; }",
    );
    assert_ne!(normal, TECHNIQUE);
    let output = run(
        &actions(
            &normal,
            "A cast $technique; A choose for $technique choice 0 = $found;",
        ),
        true,
    );
    fact(&output, "$attacker.zone = battlefield;");
    fact(&output, "$found.zone = A.hand;");
    search_requires_a_card_and_shuffles_after_moving_it(&normal);
}

fn search_requires_a_card_and_shuffles_after_moving_it(source: &str) {
    let declined = actions(
        source,
        "A cast $technique; A choose for $technique choice 0 = [];",
    );
    run(&declined, false);
    // Multiple remaining cards require an actual randomized permutation event.
    let source = source.replace("state {", "state { card \"Welding Jar\" as $second { owner = A; zone = library; } card \"Welding Jar\" as $third { owner = A; zone = library; }");
    let source = actions(
        &source,
        "A cast $technique; A choose for $technique choice 0 = $found;",
    );
    let (result, _) = execute(&source, true);
    let events = result
        .fixture
        .engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .collect::<Vec<_>>();
    let found = result.lineages["found"];
    let moved = events.iter().position(|event| {
        matches!(&event.kind, MagicEventKind::ZoneChanged(changes) if changes.transitions.iter().any(|transition| transition.last_known.object.provenance.lineage == found))
    }).unwrap();
    let shuffles = events
        .iter()
        .enumerate()
        .filter_map(|(index, event)| {
            if let MagicEventKind::RegionShuffled(shuffle) = &event.kind {
                Some((index, shuffle))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(shuffles.len(), 1);
    let (index, shuffle) = shuffles[0];
    assert!(index > moved);
    let aliases = crate::observe::live_aliases(&result.fixture.engine, &result.lineages);
    let remaining = [aliases["left"], aliases["second"], aliases["third"]];
    assert_eq!(shuffle.before.len(), remaining.len());
    assert!(
        remaining
            .iter()
            .all(|id| shuffle.before.contains(id) && shuffle.after.contains(id))
    );
    assert!(!shuffle.after.contains(&aliases["found"]));
    assert!(!shuffle.draws.is_empty());
    assert_ne!(shuffle.rng_before, shuffle.rng_after);
}
