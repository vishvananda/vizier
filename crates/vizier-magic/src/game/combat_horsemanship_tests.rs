use super::test_support::*;
use super::{BlockAssignment, CommandRejection, MagicCommand};
use vizier_core::{MatchId, PlayerId};

pub(super) fn only_horsemanship_blocks_horsemanship_and_ground_creatures_stay_blockable() {
    let attacker_id = "00000000-0000-4000-8000-00000000a731";
    let blocker_id = "00000000-0000-4000-8000-00000000a732";
    for (attacking, blocking, legal) in [
        ("Horsemanship", "", false),
        ("Horsemanship", "Flying", false),
        ("Horsemanship", "Reach", false),
        ("Horsemanship", "Horsemanship", true),
        ("", "Horsemanship", true),
        ("Flying", "Horsemanship", false),
        ("Flying, horsemanship", "Horsemanship", false),
        ("Flying, horsemanship", "Flying, horsemanship", true),
    ] {
        let cards = [(attacker_id, attacking), (blocker_id, blocking)]
            .map(|(id, text)| {
                let keywords = text
                    .split(", ")
                    .filter(|s| !s.is_empty())
                    .map(|s| {
                        if s == "horsemanship" {
                            "Horsemanship"
                        } else {
                            s
                        }
                    })
                    .collect::<Vec<_>>();
                serde_json::json!({
                    "oracle_id": id, "name": id, "layout": "normal",
                    "mana_cost": "{1}", "type_line": "Artifact Creature — Construct",
                    "oracle_text": text, "power": "2", "toughness": "2", "keywords": keywords,
                })
                .to_string()
            })
            .join("\n");
        let (mut engine, _, mut driver, attacker, blocker) = setup_two_creatures(
            MatchId(*b"horsemanshiptest"),
            &format!("{CARDS}\n{cards}"),
            attacker_id,
            blocker_id,
        );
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
