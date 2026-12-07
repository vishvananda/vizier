//! Recipient impact: existing attached characteristics, enchant predicates,
//! entry triggers, optional discard, graveyard costs, regeneration and conditional
//! cleanup captures. No production representation changes. Owners are the Oracle
//! compiler's aura/trigger/activation parsers and MTG attachment, cost, regeneration
//! and schedule evaluators. Positive proof: the seven assigned set cases. Negative
//! and boundary proof below covers costs, targets, timing, upkeep choices, entry,
//! exile, source departure and resolution, with native replay. Recipient support
//! remains unverified without a source-bound report from unified integration.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const SEAS: &str = include_str!("testdata/spreading-seas-mutations-original.mtg");
const HAMMER: &str = include_str!("../../../compliance/cases/sets/M20/colossus-hammer.mtg");
const ENCASE: &str = include_str!("../../../compliance/cases/sets/DTK/encase-in-ice.mtg");
const MOLTEN: &str = include_str!("../../../compliance/cases/sets/SOM/molten-tail-masticore.mtg");
const MASTICORE: &str = include_str!("../../../compliance/cases/sets/UDS/masticore.mtg");
const THIN: &str = include_str!("../../../compliance/cases/sets/MH1/on-thin-ice.mtg");
const WARD: &str = include_str!("../../../compliance/cases/sets/VIS/relic-ward.mtg");
const WARD_REVIEW: &str = include_str!("testdata/relic-ward-legacy-review.mtg");

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn run(source: &str, legal: bool) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Spreading Seas",
            "Colossus Hammer",
            "Encase in Ice",
            "Molten-Tail Masticore",
            "Masticore",
            "On Thin Ice",
            "Relic Ward",
            "Balduvian Bears",
            "Elite Vanguard",
            "Barony Vampire",
            "Chromanticore",
            "Urza's Bauble",
            "Doom Blade",
            "Swords to Plowshares",
            "Disenchant",
            "Demystify",
            "Wind Drake",
            "Snow-Covered Plains",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "aura-masticore-review.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input)
        .unwrap_or_else(|error| panic!("{error:?}\n{source}"));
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
    let accepted = input.actions.len() - usize::from(!legal);
    assert!(
        result.report.outcomes[..accepted]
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
        assert!(
            !matches!(
                result.report.diagnostic.as_deref(),
                Some("no_priority" | "priority_unavailable" | "decision_pending")
            ),
            "{:?}",
            result.report
        );
    }
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn main_phase(source: &str) -> String {
    source
        .replace(
            "active = B; phase = ending; step = end; upcoming = [A, B]",
            "active = A; phase = precombat_main; step = none; upcoming = [B, A]",
        )
        .replace(
            "holder = B; started_with = B",
            "holder = A; started_with = A",
        )
        .replace(
            "  card \"Forest\" as $discard { owner = A; zone = hand; }\n",
            "",
        )
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

pub(crate) fn land_and_color_enchant_restrictions_and_untap_boundaries() {
    facts(
        &run(SEAS, true),
        &[
            "A.cards_drawn = 1;",
            "$land.subtypes = [\"Island\"];",
            "A.life = 22;",
        ],
    );
    let nonland = SEAS.replace(
        "types = [land]; subtypes = [plains];",
        "types = [artifact];",
    );
    run(&actions(&nonland, "A cast $seas targeting $land;"), false);
    let opponent = SEAS.replace(
        "card @land as $land { owner = A; controller = A;",
        "card @land as $land { owner = B; controller = B;",
    );
    facts(
        &run(&actions(&opponent, "A cast $seas targeting $land;"), true),
        &["$land.subtypes = [\"Island\"];", "A.cards_drawn = 1;"],
    );
    for creature in ["Goblin Assailant", "Balduvian Bears"] {
        let source = ENCASE.replace("Goblin Assailant", creature);
        facts(
            &run(&source, true),
            &[
                "$creature.tapped = true;",
                "$other.tapped = false;",
                "turn.active_player = B;",
                "turn.step = upkeep;",
            ],
        );
        facts(
            &run(&actions(&source, "A cast $ice targeting $creature;"), true),
            &["$creature.tapped = true;", "turn.active_player = A;"],
        );
    }
    for creature in ["Elite Vanguard", "Wind Drake", "Barony Vampire"] {
        let source = ENCASE.replace("Goblin Assailant", creature);
        run(&actions(&source, "A cast $ice targeting $creature;"), false);
    }
    let noncreature = ENCASE.replace("Goblin Assailant", "Urza's Bauble");
    run(
        &actions(&noncreature, "A cast $ice targeting $creature;"),
        false,
    );
    let multicolor = ENCASE.replace("Goblin Assailant", "Chromanticore");
    facts(&run(&multicolor, true), &["$creature.tapped = true;"]);
    let removal = ENCASE.replace(
        "mana A = { blue: 1, colorless: 1 };",
        "mana A = { blue: 1, colorless: 1, white: 1 };",
    );
    facts(
        &run(
            &actions(
                &removal,
                "A cast $ice targeting $creature; A cast \"Demystify\" as $remove targeting $ice; A pass priority; B pass priority;",
            ),
            true,
        ),
        &["$creature.tapped = false;", "$ice.zone = A.graveyard;"],
    );
}

pub(crate) fn equip_cost_timing_and_attachment_lifetime() {
    let equip = "A activate $hammer ability printed 2 targeting $carrier;";
    facts(
        &run(&actions(HAMMER, equip), true),
        &["$carrier.power = 12;", "$carrier.toughness = 12;"],
    );
    run(
        &actions(&HAMMER.replace("colorless: 8", "colorless: 7"), equip),
        false,
    );
    run(
        &actions(
            &HAMMER.replace(
                "card \"Wind Drake\" as $carrier { owner = A; controller = A;",
                "card \"Wind Drake\" as $carrier { owner = B; controller = B;",
            ),
            equip,
        ),
        false,
    );
    let upkeep = HAMMER.replace("state {", "state {\nturn { number = 2; active = A; phase = beginning; step = upkeep; upcoming = [B, A]; }");
    run(&actions(&upkeep, equip), false);
    let opponent_turn = HAMMER.replace("state {", "state {\nturn { number = 2; active = B; phase = precombat_main; step = none; upcoming = [A, B]; }\npriority { holder = A; started_with = A; passed = []; }");
    run(&actions(&opponent_turn, equip), false);
    let source = HAMMER.replace(
        "mana A = { colorless: 8 };",
        "mana A = { colorless: 8, white: 1 };",
    );
    run(
        &actions(
            &source,
            &format!("A cast \"Swords to Plowshares\" as $probe targeting $carrier hold; {equip}"),
        ),
        false,
    );
    let source = HAMMER.replace(
        "mana A = { colorless: 8 };",
        "mana A = { colorless: 9, white: 1 };",
    );
    facts(
        &run(
            &actions(
                &source,
                &format!("{equip} A cast \"Disenchant\" as $remove targeting $hammer;"),
            ),
            true,
        ),
        &[
            "$carrier.power = 2;",
            "$carrier.toughness = 2;",
            "$hammer.zone = A.graveyard;",
        ],
    );
    let source = HAMMER.replace("mana A =", "card \"Wind Drake\" as $second { owner = A; controller = A; zone = battlefield; }\nmana A =").replace("colorless: 8", "colorless: 16");
    facts(
        &run(
            &actions(
                &source,
                &format!("{equip} A activate $hammer ability printed 2 targeting $second;"),
            ),
            true,
        ),
        &[
            "$carrier.power = 2;",
            "$carrier.toughness = 2;",
            "$second.power = 12;",
            "$second.toughness = 12;",
        ],
    );
}

pub(crate) fn damage_costs_regeneration_and_upkeep_choices() {
    for canonical in [MASTICORE, MOLTEN] {
        let source = main_phase(canonical)
            .replace(
                "mana A = { colorless: 4 };",
                "mana A = { colorless: 4, black: 2 };",
            )
            .replace(
                "mana A = { colorless: 6 };",
                "mana A = { colorless: 6, black: 2 };",
            );
        let source = source.as_str();
        let regen = "A activate $masticore ability printed 3;";
        let short = source
            .replace("colorless: 6", "colorless: 1")
            .replace("colorless: 4", "colorless: 1")
            .replace("black: 2", "black: 0");
        run(&actions(&short, regen), false);
        facts(
            &run(&actions(source, regen), true),
            &["$masticore.tapped = false;", "$masticore.damage = 1;"],
        );
        facts(
            &run(
                &actions(
                    source,
                    &format!("{regen} A cast \"Doom Blade\" as $first targeting $masticore;"),
                ),
                true,
            ),
            &[
                "$masticore.zone = battlefield;",
                "$masticore.tapped = true;",
                "$masticore.damage = 0;",
            ],
        );
        facts(
            &run(
                &actions(
                    source,
                    &format!(
                        "{regen} A cast \"Doom Blade\" as $first targeting $masticore; A cast \"Doom Blade\" as $second targeting $masticore;"
                    ),
                ),
                true,
            ),
            &["$masticore.zone = A.graveyard;"],
        );
        let upkeep = source
            .replace(
                "active = A; phase = precombat_main; step = none; upcoming = [B, A]",
                "active = B; phase = ending; step = end; upcoming = [A, B]",
            )
            .replace(
                "holder = A; started_with = A",
                "holder = B; started_with = B",
            )
            .replace(
                "  mana A =",
                "  card \"Forest\" as $discard { owner = A; zone = hand; }\n  mana A =",
            );
        let advance = "B pass priority; A pass priority; A pass priority; B pass priority;";
        facts(
            &run(
                &actions(
                    &upkeep,
                    &format!("{advance} A choose for $masticore choice 0 = $discard;"),
                ),
                true,
            ),
            &[
                "$discard.zone = A.graveyard;",
                "$masticore.zone = battlefield;",
            ],
        );
        facts(
            &run(
                &actions(
                    &upkeep,
                    &format!("{advance} A choose for $masticore choice 0 = [];"),
                ),
                true,
            ),
            &["$discard.zone = A.hand;", "$masticore.zone = A.graveyard;"],
        );
    }
    let masticore = main_phase(MASTICORE).replace(
        "\"Dwarven Trader\" as $target",
        "\"Catacomb Slug\" as $target",
    );
    let molten = main_phase(MOLTEN);
    run(
        &actions(
            &masticore,
            "A activate $masticore ability printed 2 targeting B;",
        ),
        false,
    );
    facts(
        &run(
            &actions(
                &masticore,
                "A activate $masticore ability printed 2 targeting $target; A activate $masticore ability printed 2 targeting $target;",
            ),
            true,
        ),
        &["$target.damage = 2;"],
    );
    let damage = "A activate $masticore ability printed 2 hold creating $damage choosing { exile = $food; target_group 1 = [B]; }; A pass priority; B pass priority;";
    facts(
        &run(&actions(&molten, damage), true),
        &["B.life = 16;", "$food.zone = exile;"],
    );
    let first = "A activate $masticore ability printed 2 hold creating $damage choosing { exile = $food; target_group 1 = [$target]; };";
    facts(
        &run(
            &actions(
                &molten,
                &format!("{first} A pass priority; B pass priority;"),
            ),
            true,
        ),
        &["$target.damage = 4;", "$food.zone = exile;"],
    );
    for source in [
        molten.replace(
            "\"Catacomb Slug\" as $target",
            "\"Urza's Bauble\" as $target",
        ),
        molten.replace(
            "owner = A; zone = A.graveyard;",
            "owner = B; zone = B.graveyard;",
        ),
        molten.replace("owner = A; zone = A.graveyard;", "owner = A; zone = hand;"),
        molten.replace("colorless: 6", "colorless: 3"),
    ] {
        run(&actions(&source, first), false);
    }
    let repeat = molten.replace("colorless: 6", "colorless: 8");
    run(
        &actions(
            &repeat,
            &format!("{first} A pass priority; B pass priority; {first}"),
        ),
        false,
    );
}

pub(crate) fn linked_exile_and_conditional_cleanup_boundaries() {
    let exile = "A cast $ice targeting $land; A choose for $ice choice 0 = $target; A pass priority; B pass priority;";
    facts(
        &run(&actions(THIN, exile), true),
        &[
            "$target.zone = exile;",
            "$ice.zone = battlefield;",
            "$other.zone = battlefield;",
        ],
    );
    for source in [
        THIN.replace("\"Snow-Covered Plains\"", "\"Plains\""),
        THIN.replace(
            "as $land { owner = A; controller = A;",
            "as $land { owner = B; controller = B;",
        ),
    ] {
        run(&actions(&source, "A cast $ice targeting $land;"), false);
    }
    let friendly = THIN.replace(
        "card \"Balduvian Bears\" as $target { owner = B; controller = B;",
        "card \"Balduvian Bears\" as $target { owner = A; controller = A;",
    );
    run(
        &actions(
            &friendly,
            "A cast $ice targeting $land; A choose for $ice choice 0 = $target;",
        ),
        false,
    );
    let noncreature = THIN.replace("\"Balduvian Bears\" as $target", "\"Forest\" as $target");
    run(
        &actions(
            &noncreature,
            "A cast $ice targeting $land; A choose for $ice choice 0 = $target;",
        ),
        false,
    );
    let nonland = THIN
        .replace(
            "state {",
            concat!(
                "definitions { card @snow { name = \"Snow Nonland\";",
                " supertypes = [snow]; types = [artifact]; } }\n\nstate {",
            ),
        )
        .replace("\"Snow-Covered Plains\"", "@snow");
    run(&actions(&nonland, "A cast $ice targeting $land;"), false);
    let borrowed = THIN.replace(
        "as $land { owner = A; controller = A;",
        "as $land { owner = B; controller = A;",
    );
    facts(
        &run(&actions(&borrowed, exile), true),
        &["$target.zone = exile;"],
    );
    facts(
        &run(
            &actions(
                THIN,
                "A cast $ice targeting $land hold; A pass priority; B pass priority; A choose for $ice choice 0 = $target; A cast \"Demystify\" as $destroy targeting $ice; A pass priority; B pass priority;",
            ),
            true,
        ),
        &["$target.zone = battlefield;", "$ice.zone = A.graveyard;"],
    );
    facts(
        &run(WARD, true),
        &[
            "$ward.zone = battlefield;",
            "$expiring.zone = A.graveyard;",
            "$protected.zone = battlefield;",
        ],
    );
    for actor in ["A", "B"] {
        let body = format!(
            "A cast $ward targeting $artifact; {}{actor} cast @target_spell as $spell targeting $artifact;",
            if actor == "B" {
                "A pass priority; "
            } else {
                ""
            }
        );
        run(&actions(WARD_REVIEW, &body), false);
    }
    let nonartifact = WARD_REVIEW.replace("types = [artifact];", "types = [enchantment];");
    run(
        &actions(&nonartifact, "A cast $ward targeting $artifact;"),
        false,
    );
}
