//! Skulk (CR 702.118): compare current, signed powers when declaring blockers.

pub(super) const fn allows_block(attacker_power: i64, blocker_power: i64) -> bool {
    blocker_power <= attacker_power
}

#[cfg(test)]
pub(super) mod tests {
    use crate::game::test_support::*;
    use crate::game::{BlockAssignment, CommandRejection, MagicCommand};
    use vizier_core::{MatchId, PlayerId};

    fn cards(
        attacker_text: &str,
        blocker_text: &str,
        attacker_power: i64,
        blocker_power: i64,
    ) -> String {
        let rows = [
            (
                "00000000-0000-4000-8000-00000000e118",
                attacker_text,
                attacker_power,
            ),
            (
                "00000000-0000-4000-8000-00000000e119",
                blocker_text,
                blocker_power,
            ),
        ]
        .map(|(id, text, power)| {
            serde_json::json!({
                "oracle_id": id, "name": id, "layout": "normal", "mana_cost": "{2}",
                "type_line": "Artifact Creature — Construct", "oracle_text": text,
                "power": power.to_string(), "toughness": "4", "keywords": text.split(", ")
                    .filter(|s| !s.is_empty()).collect::<Vec<_>>(),
            })
            .to_string()
        })
        .join("\n");
        format!("{CARDS}\n{rows}")
    }

    pub(in crate::game) fn signed_current_powers_and_other_evasions_control_declaration() {
        for (attacker_text, blocker_text, attacking_power, blocking_power, legal) in [
            ("Skulk", "", 2, 3, false),
            ("Skulk", "", 2, 2, true),
            ("Skulk", "", 2, 1, true),
            ("Skulk", "", -2, -1, false),
            ("Skulk", "", -2, -2, true),
            ("Skulk", "", -2, -3, true),
            ("", "", 2, 3, true),
            ("", "Skulk", 2, 3, true),
            ("Flying, Skulk", "", 2, 1, false),
            ("Flying, Skulk", "Reach", 2, 1, true),
            ("Skulk", "Reach", 2, 3, false),
        ] {
            let (mut engine, _, mut driver, attacker, blocker) = setup_two_creatures(
                MatchId(*b"skulk-combat-001"),
                &cards(attacker_text, blocker_text, attacking_power, blocking_power),
                "00000000-0000-4000-8000-00000000e118",
                "00000000-0000-4000-8000-00000000e119",
            );
            declare_attack(&mut engine, &mut driver, attacker);
            driver.checkpoint(&engine);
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

    pub(in crate::game) fn power_changes_refresh_permission_but_do_not_undo_declared_blocks() {
        let (mut engine, _, mut driver, attacker, blocker) = setup_two_creatures(
            MatchId(*b"skulk-combat-002"),
            &cards("Skulk", "", 2, 2),
            "00000000-0000-4000-8000-00000000e118",
            "00000000-0000-4000-8000-00000000e119",
        );
        declare_attack(&mut engine, &mut driver, attacker);
        assert!(engine.can_block_attacker(blocker, attacker));
        change_power(&mut engine, blocker, 1);
        assert!(!engine.can_block_attacker(blocker, attacker));
        change_power(&mut engine, attacker, 1);
        assert!(engine.can_block_attacker(blocker, attacker));
        driver.commit(
            &mut engine,
            PlayerId(2),
            MagicCommand::DeclareBlockers {
                blocks: vec![BlockAssignment { blocker, attacker }],
            },
        );
        change_power(&mut engine, blocker, 1);
        driver.pass_window(&mut engine);
        assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 20);
    }
}
