//! Recipient review: this packet composes existing Oracle keyword, activation,
//! payment, regeneration and scry owners, without changing production shapes.
//! Shared owners: vizier-content-magic-compiler (Oracle lowering), vizier-rules (typed
//! contracts), vizier-magic (combat, payment, triggers and effects), and
//! vizier-compliance (issued actions and scry choices).
//! Positive proof: the eight assigned set cases. Negative native proof and
//! duration/turn-boundary proof: the counterexamples below. Recipient admission
//! at initial, payment, choice, departure and resolution boundaries remains
//! unverified without a source-bound report from the unified integration base.
//! Paired rule proof includes `foundation.combat.flying_blocks_flying`,
//! `foundation.combat.flying_rejects_ground_blocker`,
//! `foundation.casting.prowess_creature_near_miss`,
//! `foundation.effects.regeneration_replaces_destruction`, and
//! `foundation.effects.activated_attached_untap_rejects_repeat`.

use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const KREE: &str = include_str!("../../../compliance/cases/sets/MSH/kree-commandos.mtg");
const IGUANA: &str = include_str!("../../../compliance/cases/sets/TLA/iguana-parrot.mtg");
const BATS: &str = include_str!("../../../compliance/cases/sets/AVR/marrow-bats.mtg");
const POLTERGEIST: &str =
    include_str!("../../../compliance/cases/sets/WTH/mischievous-poltergeist.mtg");
const PTERON: &str = include_str!("../../../compliance/cases/sets/DST/pteron-ghost.mtg");
const LOCUST: &str = include_str!("../../../compliance/cases/sets/MIR/locust-swarm.mtg");
const WITNESS: &str = include_str!("../../../compliance/cases/sets/THB/witness-of-tomorrows.mtg");

// Mutation probes rely on the historical free local destruction operations.
const BATS_MUTATION: &str = include_str!("testdata/marrow-bats-mutation.mtg");
const POLTERGEIST_MUTATION: &str = include_str!("testdata/mischievous-poltergeist-mutation.mtg");
const LOCUST_MUTATION: &str = include_str!("testdata/locust-swarm-mutation.mtg");
const PTERON_MUTATION: &str = include_str!("testdata/pteron-ghost-mutation.mtg");
const SENTRY_MUTATION: &str = include_str!("testdata/sentry-regeneration-mutation.mtg");

fn compiler() -> CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER
        .get_or_init(|| {
            CasePackCompiler::for_named_cards(&[
                "Kree Commandos",
                "Iguana Parrot",
                "Urza's Bauble",
                "Ornithopter",
                "Giant Growth",
                "Marrow Bats",
                "Mischievous Poltergeist",
                "Pteron Ghost",
                "Locust Swarm",
                "Sentry of the Underworld",
                "Witness of Tomorrows",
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
        "{}actions {{\n{actions}\n}}",
        source.split_once("actions {").unwrap().0
    )
}

fn execute(
    source: &str,
    category: CaseCategory,
) -> (
    ExecutedFixture,
    vizier_protocol::vizier::test::compliance::v1::ComplianceInput,
) {
    execute_with_life(source, category, None)
}

fn execute_with_life(
    source: &str,
    category: CaseCategory,
    life: Option<i64>,
) -> (
    ExecutedFixture,
    vizier_protocol::vizier::test::compliance::v1::ComplianceInput,
) {
    let parsed = parse_input(source, "flying-regeneration-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let mut input = elaborate_input(parsed, &pack).unwrap();
    if let Some(life) = life {
        // The v3 profile treats zero as an omitted starting life. Set the typed
        // initial descriptor after elaboration, before building the engine, to
        // exercise zero as well as positive insufficient life totals.
        input
            .state
            .as_mut()
            .unwrap()
            .players
            .iter_mut()
            .find(|player| player.player == "A")
            .unwrap()
            .life = life;
    }
    let fixture = build_fixture(&input, pack).unwrap();
    let executed = execute_fixture(fixture, &input).unwrap();
    assert_eq!(
        executed.report.category, category,
        "{:?}\n{source}",
        executed.report
    );
    // Negative proof must reach the intended rejection, with every setup action accepted.
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    let prior = executed.report.outcomes.len().saturating_sub(1);
    assert!(executed.report.outcomes[..prior].iter().all(|outcome| {
        matches!(
            outcome.result(),
            ActionResult::Committed | ActionResult::Suspended
        )
    }));
    if category == CaseCategory::Illegal {
        assert_eq!(
            executed.report.outcomes.last().unwrap().result(),
            ActionResult::Rejected
        );
    } else {
        assert!(executed.report.replay_checked);
    }
    (executed, input)
}

fn run(source: &str, category: CaseCategory) -> String {
    let (executed, input) = execute(source, category);
    if category == CaseCategory::Illegal {
        String::new()
    } else {
        serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
    }
}

fn combat_source(name: &str, blocker_ability: &str) -> String {
    format!(
        r#"
compliance = 3;
id = "packet.flying-counterexample";
case = "An Oracle flyer rejects ground blockers and accepts reach";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["combat", "flying"];
covers = ["702.9b"];
definitions {{
  card @blocker {{ name = "Generic Blocking Witness"; types = [creature];
    power = 0; toughness = 10; {blocker_ability} }}
}}
state {{
  card "{name}" as $flyer {{ owner = A; controller = A; zone = battlefield;
    controlled_since = before_current_turn; }}
  card @blocker as $blocker {{ owner = B; controller = B; zone = battlefield; }}
}}
actions {{
  A attack [$flyer] at B hold;
  B block [$blocker -> $flyer];
}}
"#
    )
}

pub(crate) fn assigned_flyers_reject_ground_and_accept_reach_and_flying() {
    for name in [
        "Kree Commandos",
        "Iguana Parrot",
        "Marrow Bats",
        "Mischievous Poltergeist",
        "Pteron Ghost",
        "Locust Swarm",
        "Sentry of the Underworld",
        "Witness of Tomorrows",
    ] {
        run(&combat_source(name, ""), CaseCategory::Illegal);
        for keyword in ["reach", "flying"] {
            let text = run(
                &combat_source(name, &format!("abilities {{ keyword {keyword}; }}")),
                CaseCategory::Legal,
            );
            let vigilant = matches!(
                name,
                "Kree Commandos" | "Iguana Parrot" | "Sentry of the Underworld"
            );
            assert!(
                text.contains(&format!("$flyer.tapped = {};", !vigilant)),
                "{name}: {text}"
            );
        }
    }
}

pub(crate) fn prowess_stacks_only_for_own_noncreatures_and_expires_at_cleanup() {
    for (source, alias, name, toughness) in [
        (KREE, "kree", "Kree Commandos", 1),
        (IGUANA, "iguana", "Iguana Parrot", 2),
    ] {
        let source = source.replace("state {", &format!(
            "state {{ card \"{name}\" as $opponent {{ owner = B; controller = B; zone = battlefield; }}"));
        let twice = actions(
            &source,
            "A cast \"Urza's Bauble\" as $one; A cast \"Urza's Bauble\" as $two; A cast \"Ornithopter\" as $creature;",
        );
        let text = run(&twice, CaseCategory::Legal);
        assert!(text.contains(&format!("${alias}.power = 4;")));
        assert!(text.contains(&format!("${alias}.toughness = {};", toughness + 2)));
        assert!(text.contains("$opponent.power = 2;"));
        assert!(text.contains(&format!("$opponent.toughness = {toughness};")));
        let ending = source
            .replace("state {", "state { turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }")
            .replace("mana A = {", "mana A = { green: 2,");
        let expired = actions(
            &ending,
            &format!(
                "A cast \"Giant Growth\" as $one targeting ${alias}; A cast \"Giant Growth\" as $two targeting ${alias}; A pass priority; B pass priority;"
            ),
        );
        let text = run(&expired, CaseCategory::Legal);
        assert!(text.contains(&format!("${alias}.power = 2;")));
        assert!(text.contains(&format!("${alias}.toughness = {toughness};")));
    }
}

pub(crate) fn regeneration_life_and_colored_mana_costs_are_required() {
    for (source, alias, cost) in [
        (BATS, "bats", 4),
        (POLTERGEIST, "poltergeist", 1),
        (SENTRY_MUTATION, "sentry", 3),
    ] {
        let activation = format!("A activate ${alias} ability printed 2;");
        execute_with_life(
            &actions(source, &activation),
            CaseCategory::Illegal,
            Some(cost - 1),
        );
        // Paying exactly the remaining life is legal, even though state-based actions end the game.
        let exact = source.replace("life = 20", &format!("life = {cost}"));
        // Inspect the terminal engine state: the unresolved activation has no
        // portable alias, and the game cannot accept automatic priority passes.
        let (executed, _) = execute(
            &actions(
                &exact,
                &format!("A activate ${alias} ability printed 2 hold;"),
            ),
            CaseCategory::Legal,
        );
        let player = executed.fixture.players["A"];
        assert_eq!(
            executed.fixture.engine.state().active_instance().players[&player]
                .life
                .get(),
            0
        );
        let twice = actions(
            &source.replace("white: 1, black: 1", "white: 2, black: 2"),
            &format!("{activation} {activation}"),
        );
        let text = run(&twice, CaseCategory::Legal);
        assert!(text.contains(&format!("A.life = {};", 20 - cost * 2)));
    }
    for mana in [
        "white: 0, black: 1",
        "white: 1, black: 0",
        "blue: 1, black: 1",
        "white: 1, green: 1",
    ] {
        let source = SENTRY_MUTATION.replace("white: 1, black: 1", mana);
        run(
            &actions(&source, "A activate $sentry ability printed 2;"),
            CaseCategory::Illegal,
        );
    }
}

pub(crate) fn regeneration_shields_are_single_use_and_multiple_activations_stack() {
    for (source, alias) in [
        (BATS_MUTATION, "bats"),
        (POLTERGEIST_MUTATION, "poltergeist"),
        (SENTRY_MUTATION, "sentry"),
        (LOCUST_MUTATION, "locust"),
    ] {
        let activation = format!("A activate ${alias} ability printed 2;");
        let first = format!("A cast @destroy_creature as $one targeting ${alias};");
        let second = format!("A cast @destroy_creature as $two targeting ${alias};");
        let text = run(
            &actions(source, &format!("{activation} {first} {second}")),
            CaseCategory::Legal,
        );
        assert!(text.contains(&format!("${alias}.zone = A.graveyard;")));
        let source = source.replace("white: 1, black: 1", "white: 2, black: 2");
        let text = run(
            &actions(
                &source,
                &format!(
                    "{activation} {activation} {first} A choose for ${alias} choice 0 = 1; {second}"
                ),
            ),
            CaseCategory::Legal,
        );
        assert!(text.contains(&format!("${alias}.zone = battlefield;")));
        assert!(text.contains(&format!("${alias}.tapped = true;")));
    }
}

pub(crate) fn unused_regeneration_shields_expire_at_cleanup() {
    for (source, alias) in [
        (BATS_MUTATION, "bats"),
        (POLTERGEIST_MUTATION, "poltergeist"),
        (SENTRY_MUTATION, "sentry"),
        (LOCUST_MUTATION, "locust"),
    ] {
        let source = if alias == "locust" {
            source.replace(
                "phase = precombat_main; step = none;",
                "phase = ending; step = end;",
            )
        } else {
            source.replace("state {", "state { turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }")
        };
        let source = actions(
            &source,
            &format!(
                "A activate ${alias} ability printed 2; A pass priority; B pass priority; B pass priority; A cast @destroy_creature as $destroy targeting ${alias};"
            ),
        );
        let text = run(&source, CaseCategory::Legal);
        assert!(text.contains("turn.active_player = B;"));
        assert!(text.contains(&format!("${alias}.zone = A.graveyard;")));
    }
}

pub(crate) fn pteron_targets_any_artifact_but_not_nonartifacts() {
    run(PTERON, CaseCategory::Legal);
    let opponent = PTERON_MUTATION.replace(
        "card @artifact_creature as $artifact { owner = A; controller = A;",
        "card @artifact_creature as $artifact { owner = B; controller = B;",
    );
    let text = run(&opponent, CaseCategory::Legal);
    assert!(text.contains("$pteron.zone = A.graveyard;"));
    assert!(text.contains("$artifact.zone = battlefield;"));
    assert!(text.contains("$artifact.tapped = true;"));
    let noncreature = opponent
        .replace("types = [artifact, creature];", "types = [artifact];")
        .replace("damage = 1;", "damage = 0;");
    let text = run(&noncreature, CaseCategory::Legal);
    assert!(text.contains("$artifact.zone = battlefield;"));
    assert!(text.contains("$artifact.tapped = true;"));
    let wrong = PTERON_MUTATION.replace("types = [artifact, creature];", "types = [creature];");
    run(
        &actions(
            &wrong,
            "A activate $pteron ability printed 2 targeting $artifact;",
        ),
        CaseCategory::Illegal,
    );
    run(
        &actions(
            PTERON_MUTATION,
            "A activate $pteron ability printed 2 targeting $pteron;",
        ),
        CaseCategory::Illegal,
    );
    let consumed = actions(
        PTERON_MUTATION,
        "A activate $pteron ability printed 2 targeting $artifact; A cast @destroy_artifact as $one targeting $artifact; A cast @destroy_artifact as $two targeting $artifact;",
    );
    let text = run(&consumed, CaseCategory::Legal);
    assert!(text.contains("$artifact.zone = A.graveyard;"));
}

pub(crate) fn locust_untap_limit_is_per_instance_and_resets_on_opponents_turn() {
    let repeated = LOCUST.replace("green: 2", "green: 3");
    let repeated = actions(
        &repeated,
        "A activate $locust ability printed 3; A activate $locust ability printed 3;",
    );
    run(&repeated, CaseCategory::Illegal);
    let source = LOCUST.replace("state {", "state { card \"Locust Swarm\" as $other { owner = A; controller = A; zone = battlefield; tapped = true; }");
    let text = run(
        &actions(
            &source,
            "A activate $locust ability printed 3; A activate $other ability printed 3;",
        ),
        CaseCategory::Legal,
    );
    assert!(text.contains("$other.tapped = false;"));
    let source = LOCUST
        .replace(
            "phase = precombat_main; step = none;",
            "phase = ending; step = end;",
        )
        .replace(
            "state {",
            "state { card \"Forest\" as $forest { owner = A; controller = A; zone = battlefield; }",
        );
    let text = run(
        &actions(
            &source,
            "A activate $locust ability printed 3; A pass priority; B pass priority; B pass priority; A activate $forest ability printed 1; A activate $locust ability printed 3;",
        ),
        CaseCategory::Legal,
    );
    assert!(text.contains("turn.active_player = B;"));
    assert!(text.contains("$forest.tapped = true;"));
    assert!(text.contains("$locust.tapped = false;"));
    run(
        &actions(
            &LOCUST.replace("green: 2", "blue: 2"),
            "A activate $locust ability printed 3;",
        ),
        CaseCategory::Illegal,
    );
}

pub(crate) fn witness_scry_can_keep_or_bottom_and_requires_full_payment() {
    let keep = actions(
        WITNESS,
        "A activate $witness ability printed 2; A choose for $witness choice 0 = [];",
    );
    let text = run(&keep, CaseCategory::Legal);
    assert!(text.contains("A.library.objects = [$bottom, $first];"));
    assert!(text.contains("$witness.tapped = false;"));
    for mana in ["blue: 1, green: 2", "green: 4"] {
        let source = WITNESS.replace("blue: 1, green: 3", mana);
        run(
            &actions(&source, "A activate $witness ability printed 2;"),
            CaseCategory::Illegal,
        );
    }
}
