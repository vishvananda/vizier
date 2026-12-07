//! Recipient impact: existing `SourceOrMatching` entry triggers, optional
//! `ChangeObjectCounters`, combat keywords, self tapped-target cost modifiers,
//! zone moves and the cantrip composition; no representation changes.
//! The canonical set cases cover positive choices, near misses, payment and
//! resolution. These counterexamples cover decline, combat prohibitions,
//! insufficient payment and target loss. Shared owners include
//! `vizier-engine::counter`, `cost_tapped_target` and the ordinary combat hooks.
//! Foundation proof is linked in each card's support shard, including
//! `foundation.effects.ally_counter_declined`,
//! `foundation.effects.ally_counter_near_misses`,
//! `foundation.combat.defender_rejects_attacker`,
//! `foundation.combat.flying_rejects_ground_blocker` and
//! `foundation.mana.self_target_discount_untapped_no_discount`.
//! Recipient support remains unverified on this lane; native replay is not
//! `PlayerView` admission.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const ALLIES: [(&str, &str, &str); 4] = [
    (
        include_str!("testdata/bojuka-brigand-probe.mtg"),
        "Bojuka Brigand",
        "brigand",
    ),
    (
        include_str!("testdata/makindi-shieldmate-ally-original.mtg"),
        "Makindi Shieldmate",
        "shieldmate",
    ),
    (
        include_str!("testdata/kazandu-blademaster-ally-original.mtg"),
        "Kazandu Blademaster",
        "blademaster",
    ),
    (
        include_str!("testdata/umara-raptor-ally-original.mtg"),
        "Umara Raptor",
        "raptor",
    ),
];
const REMOVAL: [(&str, &str); 3] = [
    (
        include_str!("testdata/ajani-s-response-probe.mtg"),
        "Ajani's Response",
    ),
    (
        include_str!("testdata/grounded-for-life-probe.mtg"),
        "Grounded for Life",
    ),
    (
        include_str!("testdata/luminous-rebuke-probe.mtg"),
        "Luminous Rebuke",
    ),
];
const BOUNCE: &str = include_str!("testdata/fantastic-bounce-probe.mtg");

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Bojuka Brigand",
            "Makindi Shieldmate",
            "Kazandu Blademaster",
            "Umara Raptor",
            "Ajani's Response",
            "Grounded for Life",
            "Luminous Rebuke",
            "Fantastic Bounce",
            "Devoted Hero",
            "Balduvian Bears",
            "Dwarven Trader",
            "Urza's Bauble",
            "Welding Jar",
            "Unsummon",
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
    let header = source.split_once("state {").unwrap().0;
    format!("{header}state {{ {state} }}\nactions {{ {actions} }}")
}

fn run(source: &str, legal: bool) -> String {
    let parsed = parse_input(source, "ally-discount-review.mtg").unwrap();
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
            ))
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

pub(crate) fn every_ally_may_decline_its_own_entry_and_accept_later() {
    for (source, _, alias) in ALLIES {
        let source = source.replace(
            &format!("A choose for ${alias} choice 0 = ${alias};"),
            "A cancel decision;",
        );
        let output = run(&source, true);
        facts(
            &output,
            &[&format!(
                "${alias}.power = {};",
                i32::from(alias != "shieldmate")
            )],
        );
        let source = source.replacen(
            "A cast @ally as $ally;\n  A cancel decision;",
            &format!("A cast @ally as $ally;\n  A choose for ${alias} choice 0 = ${alias};"),
            1,
        );
        facts(
            &run(&source, true),
            &[&format!(
                "${alias}.power = {};",
                if alias == "shieldmate" { 1 } else { 2 }
            )],
        );
    }
}

pub(crate) fn printed_combat_abilities_constrain_legal_actions() {
    for (source, name, alias) in [ALLIES[0], ALLIES[1]] {
        let state = format!(
            "card \"{name}\" as ${alias} {{ owner = A; zone = battlefield; controlled_since = before_current_turn; }}
             card \"Balduvian Bears\" as $opponent {{ owner = B; zone = battlefield; controlled_since = before_current_turn; }}"
        );
        let actions = if alias == "brigand" {
            "B attack [$opponent] at A hold; A block [$brigand -> $opponent];"
        } else {
            "A attack [$shieldmate] at B hold;"
        };
        run(&scenario(source, &state, actions), false);
    }
    let state = "card \"Kazandu Blademaster\" as $blademaster { owner = A; zone = battlefield; controlled_since = before_current_turn; }
        card \"Dwarven Trader\" as $blocker { owner = B; zone = battlefield; }";
    let source = ALLIES[2].0;
    facts(
        &run(
            &scenario(
                source,
                state,
                "A attack [$blademaster] at B hold; B block [$blocker -> $blademaster];",
            ),
            true,
        ),
        &[
            "$blademaster.zone = battlefield;",
            "$blademaster.damage = 0;",
            "$blademaster.tapped = false;",
            "$blocker.zone = B.graveyard;",
        ],
    );
    let state = "card \"Umara Raptor\" as $raptor { owner = A; zone = battlefield; controlled_since = before_current_turn; }
        card \"Balduvian Bears\" as $blocker { owner = B; zone = battlefield; }";
    run(
        &scenario(
            ALLIES[3].0,
            state,
            "A attack [$raptor] at B hold; B block [$blocker -> $raptor];",
        ),
        false,
    );
}

pub(crate) fn removal_discounts_require_the_selected_creature_and_colored_payment() {
    for (source, name) in REMOVAL {
        for (tapped, mana) in [
            (false, "white: 1, colorless: 1"),
            (true, "white: 1"),
            (true, "colorless: 2"),
        ] {
            let state = format!(
                "card \"{name}\" as $spell {{ owner = A; zone = hand; }}
                 card \"Balduvian Bears\" as $target {{ owner = B; zone = battlefield; tapped = {tapped}; }}
                 card \"Balduvian Bears\" as $other {{ owner = B; zone = battlefield; tapped = true; }}
                 mana A = {{ {mana} }};"
            );
            run(
                &scenario(source, &state, "A cast $spell targeting $target;"),
                false,
            );
        }
    }
}

pub(crate) fn bounce_rejects_land_and_limits_its_discount_to_tapped_creatures() {
    for (kind, tapped, mana) in [
        ("creature", false, "blue: 1, colorless: 1"),
        ("artifact", true, "blue: 1, colorless: 1"),
        ("creature", true, "colorless: 2"),
        ("creature", true, "blue: 1"),
        ("land", false, "blue: 1, colorless: 3"),
    ] {
        let card = match kind {
            "creature" => "Balduvian Bears",
            "artifact" => "Urza's Bauble",
            "land" => "Forest",
            _ => unreachable!(),
        };
        let state = format!(
            "card \"Fantastic Bounce\" as $spell {{ owner = A; zone = hand; }}
             card \"{card}\" as $target {{ owner = B; zone = battlefield; tapped = {tapped}; }}
             mana A = {{ {mana} }};"
        );
        run(
            &scenario(BOUNCE, &state, "A cast $spell targeting $target;"),
            false,
        );
    }
}

pub(crate) fn bounce_does_not_draw_when_its_only_target_leaves() {
    let source = BOUNCE;
    let state = "card \"Fantastic Bounce\" as $spell { owner = A; zone = hand; }
        card \"Balduvian Bears\" as $target { owner = B; controller = A; zone = battlefield; tapped = true; }
        card \"Welding Jar\" as $drawn { owner = A; zone = library; }
        mana A = { blue: 2, colorless: 1 };";
    facts(
        &run(
            &scenario(
                source,
                state,
                "A cast $spell targeting $target hold; A cast \"Unsummon\" as $remove targeting $target;",
            ),
            true,
        ),
        &[
            "$spell.zone = A.graveyard;",
            "$target.zone = B.hand;",
            "$drawn.zone = A.library;",
            "A.cards_drawn = 0;",
        ],
    );
}
