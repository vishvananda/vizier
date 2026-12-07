use super::test_support::*;
use super::{BlockAssignment, CommandRejection, MagicCommand};
use vizier_core::{MatchId, PlayerId};

const ATTACKER: &str = "00000000-0000-4000-8000-00000000f721";
const BLOCKER: &str = "00000000-0000-4000-8000-00000000f722";
const RULE: &str = "Creatures with power less than this creature's power can't block it.";

fn cards(
    attacker_power: i64,
    blocker_power: i64,
    attacker_text: &str,
    blocker_text: &str,
) -> String {
    let rows = [
        (ATTACKER, attacker_power, attacker_text),
        (BLOCKER, blocker_power, blocker_text),
    ]
    .map(|(id, power, text)| {
        serde_json::json!({
            "oracle_id": id, "name": id, "layout": "normal", "mana_cost": "{2}",
            "type_line": "Artifact Creature", "power": power.to_string(), "toughness": "9",
            "oracle_text": text
        })
        .to_string()
    })
    .join("\n");
    format!("{CARDS}\n{rows}")
}

pub(super) fn signed_power_comparison_is_strict_and_belongs_to_the_attacker() {
    for (attacker_power, blocker_power, attacker_text, blocker_text, legal) in [
        (3, 2, RULE, "Reach", false),
        (3, 3, RULE, "Reach", true),
        (3, 4, RULE, "Reach", true),
        (-2, -3, RULE, "Reach", false),
        (-2, -2, RULE, "Reach", true),
        (-2, -1, RULE, "Reach", true),
        (0, -1, RULE, "Reach", false),
        (0, 0, RULE, "Reach", true),
        (3, 2, "", RULE, true),
        (3, 2, "", "Reach", true),
    ] {
        let (mut engine, _, mut driver, attacker, blocker) = setup_two_creatures(
            MatchId(*b"relative-power01"),
            &cards(attacker_power, blocker_power, attacker_text, blocker_text),
            ATTACKER,
            BLOCKER,
        );
        driver.checkpoint(&engine);
        declare_attack(&mut engine, &mut driver, attacker);
        let command = MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        };
        if legal {
            driver.commit(&mut engine, PlayerId(2), command);
        } else {
            driver.rejected(
                &mut engine,
                PlayerId(2),
                command,
                CommandRejection::IllegalBlocker,
            );
        }
    }
}

pub(super) fn both_current_powers_refresh_but_a_declared_block_remains() {
    let (mut engine, _, mut driver, attacker, blocker) = setup_two_creatures(
        MatchId(*b"relative-power02"),
        &cards(3, 3, RULE, "Reach"),
        ATTACKER,
        BLOCKER,
    );
    declare_attack(&mut engine, &mut driver, attacker);
    assert!(engine.can_block_attacker(blocker, attacker));
    change_power(&mut engine, attacker, 1);
    assert!(!engine.can_block_attacker(blocker, attacker));
    change_power(&mut engine, blocker, 1);
    assert!(engine.can_block_attacker(blocker, attacker));
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
    );
    change_power(&mut engine, attacker, 1);
    driver.pass_window(&mut engine);
    assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 20);
}
