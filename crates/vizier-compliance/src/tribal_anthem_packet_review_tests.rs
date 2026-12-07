//! Recipient impact: these eight set cases compose existing selected continuous
//! effects, combat keywords, entry destruction, flash and permanent storm copies.
//! No representation changes. Owners are the ordinary compiler's continuous and
//! trigger dispatch, MTG continuous selection/combat, and the stack-copy owner.
//! Positive evidence: set.TMT.turtle-power, set.LRW.scion-of-oona,
//! set.SHM.windbrisk-raptor, set.M19.supreme-phantom,
//! set.TMP.cloudchaser-eagle, set.ODY.aven-cloudchaser,
//! set.TLE.aang-air-nomad and set.TDM.stormscale-scion. The tests below cover
//! negative targeting/blocking, source departure and repeated instances.
//! Registered flash, flying, vigilance, shroud and storm foundations are linked
//! in the support shards. Recipient support remains unverified on this lane;
//! native checkpoint/replay proof is not `PlayerView` admission.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const TURTLE: &str = include_str!("../../../compliance/cases/sets/TMT/turtle-power.mtg");
const SCION: &str = include_str!("../../../compliance/cases/sets/LRW/scion-of-oona.mtg");
const RAPTOR: &str = include_str!("testdata/windbrisk-raptor-probe.mtg");
const PHANTOM: &str = include_str!("../../../compliance/cases/sets/M19/supreme-phantom.mtg");
const EAGLE: &str = include_str!("../../../compliance/cases/sets/TMP/cloudchaser-eagle.mtg");
const AVEN: &str = include_str!("../../../compliance/cases/sets/ODY/aven-cloudchaser.mtg");
const AANG: &str = include_str!("../../../compliance/cases/sets/TLE/aang-air-nomad.mtg");
const STORM: &str = include_str!("../../../compliance/cases/sets/TDM/stormscale-scion.mtg");

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Turtle Power!",
            "Horned Turtle",
            "Scion of Oona",
            "Cloud Sprite",
            "Eager Cadet",
            "Giant Growth",
            "Naturalize",
            "Unsummon",
            "Windbrisk Raptor",
            "Canyon Minotaur",
            "Supreme Phantom",
            "Cloudchaser Eagle",
            "Aven Cloudchaser",
            "Aang, Air Nomad",
            "Expedition Envoy",
            "Stormscale Scion",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    })
}

fn scenario(source: &str, state: &str, actions: &str) -> String {
    format!(
        "{}state {{ {state} }}\nactions {{ {actions} }}",
        source.split_once("state {").unwrap().0
    )
}

fn run(source: &str, legal: bool) -> String {
    let parsed = parse_input(source, "tribal-anthem-review.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut fixture = build_fixture(&input, pack).unwrap();
    fixture
        .engine
        .set_execution_mode(vizier_magic::ExecutionMode::Checked);
    let executed = execute_fixture(fixture, &input).unwrap();
    assert_eq!(
        executed.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{source}\n{:?}",
        executed.report
    );
    assert_eq!(
        executed.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        executed.report
    );
    let prior = input.actions.len() - usize::from(!legal);
    assert!(
        executed.report.outcomes[..prior]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )),
        "{:?}",
        executed.report
    );
    if !legal {
        assert_eq!(
            executed.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        return String::new();
    }
    assert!(executed.report.replay_checked);
    serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

pub(crate) fn scion_shroud_covers_other_faeries_not_only_creatures() {
    let state = "card \"Scion of Oona\" as $scion { owner = A; zone = battlefield; }
        card \"Cloud Sprite\" as $faerie { owner = A; zone = battlefield; }
        card \"Eager Cadet\" as $soldier { owner = A; zone = battlefield; }
        card \"Cloud Sprite\" as $opponent { owner = B; zone = battlefield; }
        mana A = { green: 1, colorless: 1 }; mana B = { green: 1 };";
    for target in ["$scion", "$soldier", "$opponent"] {
        run(
            &scenario(
                SCION,
                state,
                &format!("A cast \"Giant Growth\" as $pump targeting {target} hold;"),
            ),
            true,
        );
    }
    for actor in ["A", "B"] {
        let priority = if actor == "B" { "A pass priority;" } else { "" };
        run(
            &scenario(
                SCION,
                state,
                &format!("{priority} {actor} cast \"Giant Growth\" as $pump targeting $faerie;"),
            ),
            false,
        );
    }
    // Isolate the noncreature subtype check without importing a new card.
    let kindred = SCION.replacen(
        "state {",
        "definitions { card @kindred_faerie { name = \"Kindred Faerie Probe\"; types = [kindred, enchantment]; subtypes = [faerie]; } }\nstate {",
        1,
    );
    let kindred_state = state.replace("\"Cloud Sprite\" as $faerie", "@kindred_faerie as $faerie");
    run(
        &scenario(
            &kindred,
            &kindred_state,
            "A cast \"Naturalize\" as $remove targeting $faerie;",
        ),
        false,
    );
}

pub(crate) fn scion_rechecks_shroud_when_it_flashes_in_and_loses_it_on_departure() {
    let state = "card \"Scion of Oona\" as $scion { owner = A; zone = hand; }
        card \"Cloud Sprite\" as $faerie { owner = A; zone = battlefield; }
        mana A = { blue: 1, green: 1, colorless: 2 };";
    facts(
        &run(
            &scenario(
                SCION,
                state,
                "A cast \"Giant Growth\" as $pump targeting $faerie hold; A cast $scion;",
            ),
            true,
        ),
        &[
            "$faerie.power = 2;",
            "$faerie.toughness = 2;",
            "$pump.zone = A.graveyard;",
        ],
    );
    let state = state.replace("zone = hand", "zone = battlefield");
    facts(
        &run(
            &scenario(
                SCION,
                &state,
                "A cast \"Unsummon\" as $bounce targeting $scion; A cast \"Giant Growth\" as $pump targeting $faerie;",
            ),
            true,
        ),
        &[
            "$scion.zone = A.hand;",
            "$faerie.power = 4;",
            "$faerie.toughness = 4;",
        ],
    );
}

pub(crate) fn multiple_scions_buff_and_protect_each_other() {
    let state = "card \"Scion of Oona\" as $scion { owner = A; zone = battlefield; }
        card \"Scion of Oona\" as $second { owner = A; zone = battlefield; }
        card \"Cloud Sprite\" as $faerie { owner = A; zone = battlefield; }
        mana A = { green: 1 };";
    facts(
        &run(&scenario(SCION, state, "A pass priority;"), true),
        &[
            "$scion.power = 2;",
            "$second.power = 2;",
            "$faerie.power = 3;",
        ],
    );
    run(
        &scenario(
            SCION,
            state,
            "A cast \"Giant Growth\" as $pump targeting $scion;",
        ),
        false,
    );
}

pub(crate) fn each_printed_flyer_rejects_a_ground_blocker() {
    for (source, name) in [
        (SCION, "Scion of Oona"),
        (RAPTOR, "Windbrisk Raptor"),
        (PHANTOM, "Supreme Phantom"),
        (EAGLE, "Cloudchaser Eagle"),
        (AVEN, "Aven Cloudchaser"),
        (AANG, "Aang, Air Nomad"),
        (STORM, "Stormscale Scion"),
    ] {
        let state = format!(
            "card \"{name}\" as $flyer {{ owner = A; zone = battlefield; controlled_since = before_current_turn; }} card \"Fortress Crab\" as $ground {{ owner = B; zone = battlefield; }}"
        );
        run(
            &scenario(
                source,
                &state,
                "A attack [$flyer] at B hold; B block [$ground -> $flyer];",
            ),
            false,
        );
    }
}

pub(crate) fn selected_anthems_stack_and_end_when_their_sources_leave() {
    for (source, name, recipient, power, toughness, base_toughness) in [
        (TURTLE, "Turtle Power!", "\"Horned Turtle\"", "5", "8", "4"),
        (
            PHANTOM,
            "Supreme Phantom",
            "\"Wandering Ones\"",
            "3",
            "3",
            "1",
        ),
    ] {
        let state = format!(
            "mana A = {{ colorless: 2, white: 2, black: 2 }};
             card \"{name}\" as $first {{ owner = A; zone = battlefield; }}
             card \"{name}\" as $second {{ owner = A; zone = battlefield; }}
             card {recipient} as $recipient {{ owner = A; zone = battlefield; }}"
        );
        facts(
            &run(&scenario(source, &state, "A pass priority;"), true),
            &[
                &format!("$recipient.power = {power};"),
                &format!("$recipient.toughness = {toughness};"),
            ],
        );
        let output = run(
            &scenario(
                source,
                &state,
                "A cast \"Vindicate\" as $remove1 targeting $first; A cast \"Vindicate\" as $remove2 targeting $second;",
            ),
            true,
        );
        facts(
            &output,
            &[
                "$recipient.power = 1;",
                &format!("$recipient.toughness = {base_toughness};"),
            ],
        );
    }
}

pub(crate) fn raptor_does_not_grant_lifelink_to_blockers_or_opponents() {
    for owner in ["A", "B"] {
        let state = format!(
            "card \"Windbrisk Raptor\" as $raptor {{ owner = {owner}; zone = battlefield; }} card \"Canyon Minotaur\" as $attacker {{ owner = B; zone = battlefield; controlled_since = before_current_turn; }} card \"Canyon Minotaur\" as $blocker {{ owner = A; zone = battlefield; }}"
        );
        let output = run(
            &scenario(
                RAPTOR,
                &state,
                "B attack [$attacker] at A hold; A block [$blocker -> $attacker]; B pass priority; A pass priority;",
            ),
            true,
        );
        facts(
            &output,
            &[
                "A.life = 20;",
                if owner == "A" {
                    "B.life = 20;"
                } else {
                    "B.life = 23;"
                },
            ],
        );
    }
}

pub(crate) fn aang_vigilance_does_not_extend_to_opponents() {
    let state = "card \"Aang, Air Nomad\" as $aang { owner = A; zone = battlefield; } card \"Expedition Envoy\" as $opponent { owner = B; zone = battlefield; controlled_since = before_current_turn; }";
    facts(
        &run(
            &scenario(AANG, state, "B attack [$opponent] at A hold;"),
            true,
        ),
        &["$opponent.tapped = true;"],
    );
}

pub(crate) fn cloudchasers_require_an_enchantment_and_recheck_it_on_resolution() {
    for (source, name) in [(EAGLE, "Cloudchaser Eagle"), (AVEN, "Aven Cloudchaser")] {
        let source = source.replace("state {", "definitions { card @rock { name = \"Generic Artifact\"; types = [artifact]; } card @enchantment { name = \"Generic Enchantment\"; types = [enchantment]; } card @bounce { name = \"Generic Enchantment Bounce\"; types = [instant]; abilities { spell move_target owner_hand card_type enchantment; } } }\nstate {");
        let state = format!(
            "card \"{name}\" as $bird {{ owner = A; zone = hand; }} mana A = {{ white: 1, colorless: 3 }}; card @enchantment as $target {{ owner = A; zone = battlefield; }} card @rock as $rock {{ owner = B; zone = battlefield; }}"
        );
        run(
            &scenario(
                &source,
                &state,
                "A cast $bird; A choose for $bird choice 0 = $rock;",
            ),
            false,
        );
        run(
            &scenario(&source, &state, "A cast $bird; A cancel decision;"),
            false,
        );
        facts(
            &run(
                &scenario(
                    &source,
                    &state,
                    "A cast $bird; A choose for $bird choice 0 = $target; A cast @bounce as $bounce targeting $target;",
                ),
                true,
            ),
            &[
                "$bird.zone = battlefield;",
                "$target.zone = A.hand;",
                "stack.objects = [];",
            ],
        );
        facts(
            &run(
                &scenario(
                    &source,
                    &state,
                    "A cast $bird; A choose for $bird choice 0 = $target; A pass priority; B pass priority;",
                ),
                true,
            ),
            &["$target.zone = A.graveyard;"],
        );
        let state = format!(
            "card \"{name}\" as $bird {{ owner = A; zone = hand; }} mana A = {{ white: 1, colorless: 3 }};"
        );
        facts(
            &run(&scenario(&source, &state, "A cast $bird;"), true),
            &["$bird.zone = battlefield;", "stack.objects = [];"],
        );
    }
}

pub(crate) fn storm_zero_and_multiple_prior_casts_make_exactly_the_expected_dragons() {
    let zero = scenario(
        STORM,
        "card \"Stormscale Scion\" as $scion { owner = A; zone = hand; } mana A = { red: 2, colorless: 4 }; card \"Furnace Whelp\" as $dragon { owner = A; zone = battlefield; }",
        "A cast $scion;",
    );
    facts(
        &run(&zero, true),
        &[
            "$scion.power = 4;",
            "$scion.toughness = 4;",
            "$dragon.power = 3;",
            "A.spells_cast = 1;",
        ],
    );
    let source = STORM
        .replace("red: 2, white: 1, colorless: 4", "red: 2, white: 2, colorless: 4")
        .replace(
            "  A cast $scion hold;",
            "  A cast \"Healing Salve\" as $filler2 choosing { mode_group 1 = [mode 1]; target_group 1 = [A]; };\n  A cast $scion hold;",
        );
    let (setup, actions) = source.split_once("actions {").unwrap();
    let source = format!(
        "{setup}actions {{ {} A pass priority; B pass priority; }}",
        actions.rsplit_once('}').unwrap().0
    );
    facts(
        &run(&source, true),
        &[
            "A.spells_cast = 3;",
            "$scion.power = 6;",
            "$created_token_1.power = 6;",
            "$created_token_2.power = 6;",
            "$dragon.power = 5;",
            "stack.objects = [];",
        ],
    );
}

pub(crate) fn parsed_permanent_compositions() {
    selected_anthems_stack_and_end_when_their_sources_leave();
    cloudchasers_require_an_enchantment_and_recheck_it_on_resolution();
    storm_zero_and_multiple_prior_casts_make_exactly_the_expected_dragons();
}
