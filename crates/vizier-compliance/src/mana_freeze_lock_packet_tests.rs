//! Recipient impact: these cards compose the existing mana, attached restriction,
//! step-trigger/surveil, conditional modifier, Awaken and Casualty owners.
//! Positive and negative cases below inspect setup, choices, payment, resolution
//! and departure using native replay and serialized views of both recipients.
//! Foundation links are recorded in the eight support shards. Local paired
//! evidence does not certify the separately pinned integration lane; recipient
//! admission on that lane remains unverified.

use crate::{
    CaseCategory, CasePackCompiler, ComplianceErrorKind, ExecutionPath, build_fixture,
    elaborate_input, execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! source {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}

const CHANNEL: &str = source!("5DN/channel-the-suns");
const CHANNEL_REVIEW: &str = include_str!("testdata/channel-the-suns-mana-review.mtg");
const ENGINEER: &str = source!("RNA/gyre-engineer");
const ELDER: &str = source!("ODY/nantuko-elder");
const ELDER_REVIEW: &str = include_str!("testdata/nantuko-elder-mana-review.mtg");
const MIND: &str = source!("BLB/mindwhisker");
const RUSH: &str = source!("BFZ/rush-of-ice");
// The zero-power and target-removal mutations below use the original local
// definitions. The portable set fixture exercises the printed payment.
const NUISANCE: &str = include_str!("testdata/rooftop-nuisance-cost-and-freeze-original.mtg");
const SENTENCE: &str = source!("BRO/prison-sentence");
const SENTENCE_REVIEW: &str = include_str!("testdata/prison-sentence-legacy-review.mtg");

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn append(source: &str, body: &str) -> String {
    let (prefix, _) = source.rsplit_once('}').unwrap();
    format!("{prefix}\n{body}\n}}")
}

fn run(source: &str, legal: bool) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Channel the Suns",
            "Black Lotus",
            "Coral Helm",
            "Dwarven Trader",
            "Shivan Dragon",
            "Fusion Elemental",
            "Stasis Cocoon",
            "Hedron Crawler",
            "Bottle Gnomes",
            "Sol Ring",
            "Llanowar Elves",
            "Balduvian Bears",
            "Demystify",
            "Gyre Engineer",
            "Giant Growth",
            "Reach Through Mists",
            "Nourish",
            "Nantuko Elder",
            "Spatial Contortion",
            "Craw Wurm",
            "Mindwhisker",
            "Barbarian Horde",
            "Go for the Throat",
            "Rush of Ice",
            "Rooftop Nuisance",
            "Prison Sentence",
            "Forest",
            "Island",
            "Swamp",
            "Mountain",
            "Plains",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "mana-freeze-lock-packet.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut observations = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let executed =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path);
        let result = match executed {
            Ok(result) => result,
            Err(error) => {
                assert!(
                    !legal && path == ExecutionPath::PlayerView,
                    "{path:?}: {error}\n{source}"
                );
                assert_eq!(
                    error.kind(),
                    ComplianceErrorKind::RecipientRejected,
                    "{error}"
                );
                continue;
            }
        };
        assert_eq!(
            result.report.category,
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{path:?}: {:?}\n{source}",
            result.report
        );
        assert_eq!(
            result.report.outcomes.len(),
            input.actions.len(),
            "{:?}",
            result.report
        );
        let preceding = input.actions.len() - usize::from(!legal);
        assert!(
            result.report.outcomes[..preceding]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    proto::ActionResult::Committed | proto::ActionResult::Suspended
                )),
            "{:?}",
            result.report
        );
        if legal {
            assert!(result.report.replay_checked);
            observations.push(serialize_observation(&observe(&result, &input).unwrap()).unwrap());
        } else {
            assert_eq!(
                result.report.outcomes.last().unwrap().result(),
                proto::ActionResult::Rejected
            );
            for unrelated in ["no_priority", "sorcery_timing", "pending_choice"] {
                assert_ne!(
                    result.report.diagnostic.as_deref(),
                    Some(unrelated),
                    "{:?}",
                    result.report
                );
            }
        }
    }
    if legal {
        assert_eq!(observations.len(), 2);
        assert_eq!(observations[0], observations[1]);
        observations.remove(0)
    } else {
        String::new()
    }
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

pub(crate) fn mana_is_exact_and_creature_activations_pay_tap_and_sickness() {
    facts(
        &run(CHANNEL, true),
        &["$payment.zone = battlefield;", "$drawn.zone = A.hand;"],
    );
    for source in [ENGINEER, ELDER] {
        facts(
            &run(source, true),
            &["$payment.zone = A.graveyard;", "$drawn.zone = A.hand;"],
        );
    }
    for color in ["white", "blue", "black", "red", "green"] {
        run(
            &CHANNEL_REVIEW.replace(&format!("colored {color} 1"), &format!("colored {color} 2")),
            false,
        );
    }
    run(
        &ELDER_REVIEW.replace("colorless 1, colored green 1", "colored green 2"),
        false,
    );
    run(
        &actions(
            ENGINEER,
            "A activate $engineer ability printed 1; A cast \"Nourish\";",
        ),
        false,
    );
    for (source, alias) in [(ENGINEER, "engineer"), (ELDER, "elder")] {
        let activation = format!("A activate ${alias} ability printed 1;");
        run(
            &actions(
                &source.replace(
                    "controlled_since = before_current_turn;",
                    "controlled_since = 2;",
                ),
                &activation,
            ),
            false,
        );
        run(
            &actions(
                &source.replace(
                    "controlled_since = before_current_turn;",
                    "controlled_since = before_current_turn; tapped = true;",
                ),
                &activation,
            ),
            false,
        );
        run(
            &actions(source, &format!("{activation} {activation}")),
            false,
        );
    }
}

#[test]
fn cocoon_locks_all_activations_and_combat_only_while_attached() {
    const PRINTED_COCOON: &str = source!("5DN/stasis-cocoon");
    run(PRINTED_COCOON, false);
    run(
        &PRINTED_COCOON.replace("Hedron Crawler", "Bottle Gnomes"),
        false,
    );
    // The enchant restriction includes noncreature artifacts, but no nonartifact creature.
    let artifact = PRINTED_COCOON.replace("Hedron Crawler", "Sol Ring");
    facts(
        &run(
            &actions(
                &artifact,
                "A cast \"Stasis Cocoon\" as $cocoon targeting $artifact;",
            ),
            true,
        ),
        &["$cocoon.zone = battlefield;"],
    );
    run(&artifact, false);
    run(
        &actions(
            &PRINTED_COCOON.replace("Hedron Crawler", "Llanowar Elves"),
            "A cast \"Stasis Cocoon\" as $cocoon targeting $artifact;",
        ),
        false,
    );
    let own = PRINTED_COCOON.replace("owner = B; controller = B;", "owner = A; controller = A;");
    run(
        &actions(
            &own,
            "A cast \"Stasis Cocoon\" as $cocoon targeting $artifact; A attack [$artifact] at B hold;",
        ),
        false,
    );
    let blocker = PRINTED_COCOON.replace("state {", "state { card \"Balduvian Bears\" as $attacker { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }");
    run(
        &actions(
            &blocker,
            "A cast \"Stasis Cocoon\" as $cocoon targeting $artifact; A attack [$attacker] at B hold; B block [$artifact -> $attacker];",
        ),
        false,
    );
    let removed = PRINTED_COCOON.replace("mana A = { white: 1,", "mana A = { white: 2,");
    facts(
        &run(
            &actions(
                &removed,
                "A cast \"Stasis Cocoon\" as $cocoon targeting $artifact; A cast \"Demystify\" as $remove targeting $cocoon; A pass priority; B activate $artifact ability printed 1;",
            ),
            true,
        ),
        &["$cocoon.zone = A.graveyard;", "$artifact.tapped = true;"],
    );
}

pub(crate) fn sentence_scries_for_aura_controller_and_locks_attack_block_and_activation() {
    facts(
        &run(SENTENCE, true),
        &[
            "A.library.objects = [$first, $bottom, $second];",
            "B.library.objects = [$untouched];",
        ],
    );
    let ready = SENTENCE_REVIEW.replace(
        "zone = battlefield; }",
        "zone = battlefield; controlled_since = before_current_turn; }",
    );
    run(&append(&ready, "A attack [$host] at B hold;"), false);
    for ability in ["{T}: Add {C}.", "{T}: You gain 1 life."] {
        let source = ready.replace(
            "power = 2; toughness = 4;",
            &format!("power = 2; toughness = 4; oracle_text = \"{ability}\";"),
        );
        run(
            &append(&source, "A activate $host ability printed 1;"),
            false,
        );
        let removed = crate::with_test_definitions(
            &source,
            " card @remove { name = \"Generic Sentence Removal\"; types = [instant]; oracle_text = \"Destroy target enchantment.\"; }",
        );
        facts(
            &run(
                &append(
                    &removed,
                    "A cast @remove as $remove targeting $sentence; A activate $host ability printed 1;",
                ),
                true,
            ),
            &["$sentence.zone = A.graveyard;", "$host.tapped = true;"],
        );
    }
    let opposing = ready.replace("card @host as $host { owner = A; controller = A;", "card @host as $host { owner = B; controller = B;")
        .replace("state {", "state { card @host as $attacker { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }");
    run(
        &append(
            &opposing,
            "A attack [$attacker] at B hold; B block [$host -> $attacker];",
        ),
        false,
    );
    run(
        &actions(
            &SENTENCE_REVIEW.replace("types = [creature];", "types = [artifact];"),
            "A cast $sentence targeting $host;",
        ),
        false,
    );
}

pub(crate) fn mindwhisker_threshold_tracks_own_graveyard_and_optional_surveil() {
    facts(
        &run(MIND, true),
        &[
            "$enemy.power = 2;",
            "$enemy.toughness = 3;",
            "$ally.power = 3;",
            "$mindwhisker.power = 3;",
            "$top.zone = A.graveyard;",
        ],
    );
    facts(
        &run(&actions(MIND, "B pass priority;"), true),
        &["$enemy.power = 3;"],
    );
    facts(
        &run(&MIND.replace("ordered [$top]", "ordered []"), true),
        &["$enemy.power = 3;", "A.library.objects = [$bottom, $top];"],
    );
    let twins = MIND.replace("state {", "state { card \"Mindwhisker\" as $twin { owner = A; controller = A; zone = battlefield; } card \"Barbarian Horde\" as $seventh { owner = A; zone = A.graveyard; } card \"Barbarian Horde\" as $eighth { owner = A; zone = A.graveyard; }");
    facts(
        &run(&actions(&twins, "B pass priority;"), true),
        &["$enemy.power = 1;", "$ally.power = 3;", "$twin.power = 3;"],
    );
    // Opponent graveyards do not satisfy the controller's condition.
    let opponent = MIND.replace(
        "owner = A; zone = A.graveyard;",
        "owner = B; zone = B.graveyard;",
    );
    facts(&run(&opponent, true), &["$enemy.power = 3;"]);
    // The cast is in upkeep, after the first step, so it pays from lands.
    let removal = MIND.replace("state {", "state { card \"Swamp\" as $a_swamp_1 { owner = A; controller = A; zone = battlefield; } card \"Swamp\" as $a_swamp_2 { owner = A; controller = A; zone = battlefield; }");
    assert_ne!(removal, MIND);
    facts(
        &run(
            &append(
                &removal,
                "A cast \"Go for the Throat\" as $remove targeting $mindwhisker;",
            ),
            true,
        ),
        &["$enemy.power = 3;", "$mindwhisker.zone = A.graveyard;"],
    );
}

pub(crate) fn rush_normal_and_awaken_costs_targets_and_haste_are_distinct() {
    facts(
        &run(RUSH, true),
        &[
            "B.life = 17;",
            "$target.tapped = true;",
            "$ordinary.tapped = false;",
            "$land.power = 3;",
            "$land.card_types = [\"Creature\", \"Land\"];",
        ],
    );
    let normal = RUSH.replace("blue: 1, colorless: 4", "blue: 1");
    facts(
        &run(
            &actions(
                &normal,
                "A cast $rush choosing { mode_group 1 = [mode 1]; target_group 1 = [$target]; };",
            ),
            true,
        ),
        &["$target.tapped = true;", "$land.card_types = [\"Land\"];"],
    );
    let awaken = "A cast $rush choosing { mode_group 1 = [mode 2]; target_group 1 = [$target]; target_group 2 = [$land]; };";
    // The printed Forest can supply generic mana unless it is already tapped.
    let underpaid = normal.replace(
        "controlled_since = 2;",
        "controlled_since = 2; tapped = true;",
    );
    run(&actions(&underpaid, awaken), false);
    let foreign = RUSH.replace(
        "card \"Forest\" as $land { owner = A; controller = A;",
        "card \"Forest\" as $land { owner = B; controller = B;",
    );
    run(&actions(&foreign, awaken), false);
}

pub(crate) fn nuisance_can_decline_casualty_and_rejects_insufficient_power() {
    let unpaid = actions(
        NUISANCE,
        "A cast $nuisance hold choosing { mode_group 1 = [mode 1]; target_group 1 = [$target]; }; A pass priority; B pass priority;",
    );
    facts(
        &run(&unpaid, true),
        &[
            "$fodder.zone = battlefield;",
            "$target.tapped = true;",
            "$second.tapped = false;",
            "A.cards_drawn = 1;",
        ],
    );
    let cast = "A cast $nuisance hold choosing { mode_group 1 = [mode 2]; target_group 1 = [$target]; sacrifice = $fodder; };";
    run(
        &actions(&NUISANCE.replace("power = 1;", "power = 0;"), cast),
        false,
    );
    let immediate = NUISANCE
        .split_once("  A attack [] at B;")
        .unwrap()
        .0
        .to_owned()
        + "}";
    facts(
        &run(&immediate, true),
        &[
            "$fodder.zone = A.graveyard;",
            "A.cards_drawn = 2;",
            "$target.tapped = true;",
            "$second.tapped = true;",
        ],
    );
    facts(
        &run(NUISANCE, true),
        &[
            "$target.tapped = true;",
            "$second.tapped = true;",
            "$ordinary.tapped = false;",
        ],
    );
    let removal = crate::with_test_definitions(
        NUISANCE,
        " card @remove { name = \"Generic Nuisance Target Removal\"; types = [instant]; oracle_text = \"Destroy target creature.\"; }",
    );
    let fizzled = actions(
        &removal,
        "A cast $nuisance hold choosing { mode_group 1 = [mode 1]; target_group 1 = [$target]; }; A cast @remove as $remove targeting $target hold; A pass priority; B pass priority; A pass priority; B pass priority;",
    );
    facts(
        &run(&fizzled, true),
        &[
            "$target.zone = B.graveyard;",
            "$nuisance.zone = A.graveyard;",
            "A.cards_drawn = 0;",
            "$fodder.zone = battlefield;",
        ],
    );
}

fn assert_freeze_expires(source: &str) {
    let source = crate::with_test_definitions(source, " card @turn_draw { name = \"Generic Freeze Turn Draw\"; types = [artifact]; }")
        .replace("state {", "state { zone A.library bottom_to_top { card @turn_draw as $a1; card @turn_draw as $a2; card @turn_draw as $a3; } zone B.library bottom_to_top { card @turn_draw as $b1; card @turn_draw as $b2; card @turn_draw as $b3; }");
    let output = run(
        &append(
            &source,
            "B attack [] at A; A attack [] at B; B attack [] at A;",
        ),
        true,
    );
    facts(
        &output,
        &[
            "$target.tapped = false;",
            "$ordinary.tapped = false;",
            "turn.number = 5;",
            "turn.active_player = B;",
        ],
    );
    if source.contains("set.SNC.rooftop-nuisance") {
        facts(&output, &["$second.tapped = false;"]);
    }
}

pub(crate) fn rush_expires_after_exactly_one_controller_untap() {
    assert_freeze_expires(RUSH);
}

pub(crate) fn nuisance_expires_after_exactly_one_controller_untap() {
    assert_freeze_expires(NUISANCE);
}

#[test]
fn multiple_sacrificed_mana_sources_preserve_exact_and_printed_payments() {
    let original = include_str!("testdata/multiple-sacrificed-mana-abilities-original.mtg");
    let printed = include_str!(
        "../../../compliance/cases/foundation/04-mana/multiple-sacrificed-mana-abilities.mtg"
    );
    let expected: Vec<_> =
        include_str!("testdata/multiple-sacrificed-mana-abilities-original.check")
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
            .collect();
    for source in [original, printed] {
        facts(&run(source, true), &expected);
    }
}

#[test]
fn random_discard_cost_preserves_printed_and_original_examples() {
    let original = include_str!("testdata/activated-random-discard-cost-original.mtg");
    let printed = include_str!(
        "../../../compliance/cases/foundation/04-mana/activated-random-discard-cost.mtg"
    );
    let expected: Vec<_> = include_str!("testdata/activated-random-discard-cost-original.check")
        .lines()
        .filter(|line| !line.is_empty() && *line != "legal;")
        .collect();
    for source in [original, printed] {
        facts(&run(source, true), &expected);
    }
    assert_eq!(
        include_str!("testdata/activated-random-discard-cost-requires-card-original.check").trim(),
        "illegal;"
    );
    for source in [
        include_str!("testdata/activated-random-discard-cost-requires-card-original.mtg"),
        include_str!(
            "../../../compliance/cases/foundation/04-mana/activated-random-discard-cost-requires-card.mtg"
        ),
    ] {
        run(source, false);
    }
}
