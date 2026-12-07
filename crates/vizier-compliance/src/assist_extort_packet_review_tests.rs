//! Counterexamples for the packet's existing typed compositions.
//!
//! No representation or recipient mapping changes. Shared owners are assist
//! payments, ordinary target filtering, attached combat restrictions, support,
//! graveyard-entry hand reset, modal entwine, and extort. The canonical set
//! cases prove the positive compositions; these cases exercise their boundaries.
//! Recipient admission remains unverified on this pre-cutover base.

use crate::ExecutionPath;

const BRING_DOWN: &str = include_str!("testdata/bring-down-probe.mtg");
const ENGINE: &str = include_str!("testdata/phyrexian-dragon-engine-probe.mtg");
const LAGACS: &str = include_str!("testdata/captured-by-lagacs-probe.mtg");
const WAR_PARTY: &str = include_str!("testdata/goblin-war-party-probe.mtg");
const OBEDIENCE: &str = include_str!("testdata/blind-obedience-probe.mtg");
const DRINKER: &str = include_str!("../../../compliance/cases/sets/DGM/tithe-drinker.mtg");
const KNIGHT: &str = include_str!("../../../compliance/cases/sets/GTC/knight-of-obligation.mtg");

fn with_actions(source: &str, actions: &str) -> String {
    let (setup, _) = source.split_once("actions {").unwrap();
    format!("{setup}actions {{ {actions} }}")
}

fn run_cases(cases: &[(String, u8, &[&str])]) {
    let sources = cases
        .iter()
        .map(|(source, _, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (index, (source, code, facts)) in cases.iter().enumerate() {
        let result = execute(source.as_bytes(), "packet-review", ExecutionPath::Native);
        let output = String::from_utf8_lossy(&result.output);
        assert_eq!(result.code, *code, "case {index}: {output}");
        for fact in *facts {
            assert!(
                output.contains(fact),
                "case {index}: missing {fact}: {output}"
            );
        }
    }
}

pub(crate) fn bring_down_rejects_power_below_four() {
    run_cases(&[(
        BRING_DOWN.replace(
            "\"Bonebreaker Giant\" as $target",
            "\"Hill Giant\" as $target",
        ),
        1,
        &["illegal_target_decision"],
    )]);
}

pub(crate) fn dragon_engine_hand_reset_is_optional_and_requires_graveyard_entry() {
    let decline = with_actions(
        ENGINE,
        "A activate $engine ability printed 3;
         A choose for $engine choice 0 = false;
         A pass priority; B pass priority;
         A attack [$engine] at B;",
    );
    let ordinary = with_actions(
        &ENGINE.replace("zone = A.graveyard;", "zone = A.hand;"),
        "A cast $engine;",
    );
    let empty_hand = with_actions(
        &ENGINE
            .lines()
            .filter(|line| !line.contains("as $discard"))
            .collect::<Vec<_>>()
            .join("\n"),
        "A activate $engine ability printed 3;
         A choose for $engine choice 0 = true;
         A pass priority; B pass priority;",
    );
    run_cases(&[
        (
            decline,
            0,
            &[
                "$discard1.zone = A.hand;",
                "$discard2.zone = A.hand;",
                "$draw1.zone = A.library;",
                "B.life = 16;",
            ],
        ),
        (
            ordinary,
            0,
            &[
                "$engine.zone = battlefield;",
                "$discard1.zone = A.hand;",
                "$draw1.zone = A.library;",
                "stack.objects = [];",
            ],
        ),
        (
            empty_hand,
            0,
            &[
                "$draw1.zone = A.hand;",
                "$draw2.zone = A.hand;",
                "$draw3.zone = A.hand;",
                "stack.objects = [];",
            ],
        ),
    ]);
}

pub(crate) fn captured_by_lagacs_rejects_combat_and_invalid_support_targets() {
    let prefix = "A cast $aura targeting $locked;
                  A choose for $aura choice 0 = [];
                  A pass priority; B pass priority;";
    let cases = [
        (format!("{prefix} A attack [$locked] at B hold;"), &["illegal_attacker"][..]),
        (format!("{prefix} A attack [] at B; B attack [$second] at A hold; A block [$locked -> $second];"), &["illegal_blocker"][..]),
        ("A cast $aura targeting $locked; A choose for $aura choice 0 = [$first, $first];".into(), &[][..]),
        ("A cast $aura targeting $locked; A choose for $aura choice 0 = [$first, $second, $locked];".into(), &[][..]),
        ("A cast $aura targeting $one;".into(), &["illegal_target_decision"][..]),
    ]
    .map(|(actions, facts): (String, &[&str])| (with_actions(LAGACS, &actions), 1, facts));
    run_cases(&cases);
}

pub(crate) fn goblin_war_party_modes_costs_and_snapshot_remain_distinct() {
    let paid_pool = "mana A = { colorless: 6, red: 3 };";
    assert!(
        WAR_PARTY.contains(paid_pool),
        "printed War Party mana anchor"
    );
    let single_cost = WAR_PARTY.replace(paid_pool, "mana A = { colorless: 3, red: 1 };");
    run_cases(&[
        (
            with_actions(
                &single_cost,
                "A cast $war_party choosing { mode_group 1 = [mode 1]; };",
            ),
            0,
            &[
                "$created_token_1.power = 1;",
                "$created_token_2.power = 1;",
                "$created_token_3.power = 1;",
                "$ally.power = 2;",
            ],
        ),
        (
            with_actions(
                &single_cost,
                "A cast $war_party choosing { mode_group 1 = [mode 2]; }; A attack [$ally] at B;",
            ),
            0,
            &[
                "$ally.power = 3;",
                "$ally.toughness = 3;",
                "$enemy.power = 2;",
                "B.life = 17;",
            ],
        ),
        (
            with_actions(
                &single_cost,
                "A cast $war_party choosing { mode_group 1 = [mode 1, mode 2]; };",
            ),
            1,
            &["cannot_pay"],
        ),
        (
            with_actions(
                &single_cost,
                "A cast $war_party choosing { mode_group 1 = [mode 1]; }; A attack [$created_token_1] at B;",
            ),
            1,
            &["illegal_attacker"],
        ),
        // Prove the entwined spell and the later creature were paid for
        // before checking that the late entrant cannot attack.
        (
            with_actions(
                WAR_PARTY,
                "A cast $war_party choosing { mode_group 1 = [mode 1, mode 2]; }; A cast \"Goblin Elite Infantry\" as $late;",
            ),
            0,
            &["$late.zone = battlefield;"],
        ),
        (
            with_actions(
                WAR_PARTY,
                "A cast $war_party choosing { mode_group 1 = [mode 1, mode 2]; }; A cast \"Goblin Elite Infantry\" as $late; A attack [$late] at B;",
            ),
            1,
            &["illegal_attacker"],
        ),
    ]);
}

pub(crate) fn extort_cards_accept_black_decline_and_ignore_opposing_spells() {
    let mut cases = Vec::new();
    for source in [OBEDIENCE, DRINKER, KNIGHT] {
        cases.push((
            with_actions(
                &source
                    .replace("white: 1", "black: 1")
                    .replace("white: 2", "black: 2"),
                "A cast $spell; A payment auto; A pass priority; B pass priority;",
            ),
            0,
            ["A.life = 21;", "B.life = 19;", "stack.objects = [];"],
        ));
        cases.push((
            with_actions(source, "A cast $spell; A payment cancel; A pass priority; B pass priority; A pass priority; B cast \"Dark Ritual\" as $opponent_spell;"),
            0,
            ["A.life = 20;", "B.life = 20;", "stack.objects = [];"],
        ));
    }
    let cases = cases
        .iter()
        .map(|(source, code, facts)| (source.clone(), *code, facts.as_slice()))
        .collect::<Vec<_>>();
    run_cases(&cases);
}
