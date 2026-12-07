//! Intimidate (CR 702.13b) reads the combatants' current colors and types.

use vizier_content_magic::ColorSet;

pub(super) const fn allows_block(
    attacker_colors: ColorSet,
    blocker_colors: ColorSet,
    blocker_artifact: bool,
) -> bool {
    blocker_artifact || attacker_colors.bits() & blocker_colors.bits() != 0
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::game::test_support::*;
    use crate::game::{BlockAssignment, CommandRejection, MagicCommand};
    use vizier_core::{MatchId, PlayerId};

    pub(in crate::game) fn block_permission_uses_artifacts_or_any_shared_current_color() {
        for attacker in 0..32 {
            for blocker in 0..32 {
                let attacker = ColorSet::from_bits(attacker).unwrap();
                let blocker = ColorSet::from_bits(blocker).unwrap();
                let shared = [
                    vizier_content_magic::ManaColor::White,
                    vizier_content_magic::ManaColor::Blue,
                    vizier_content_magic::ManaColor::Black,
                    vizier_content_magic::ManaColor::Red,
                    vizier_content_magic::ManaColor::Green,
                ]
                .into_iter()
                .any(|color| attacker.contains(color) && blocker.contains(color));
                assert_eq!(allows_block(attacker, blocker, false), shared);
                assert!(allows_block(attacker, blocker, true));
            }
        }
    }

    pub(in crate::game) fn printed_intimidate_controls_blocking_and_combines_with_other_restrictions()
     {
        for (text, attacking_colors, blocking_colors, artifact, blocker_text, legal) in [
            ("Intimidate", vec!["R"], vec!["B"], false, "", false),
            ("Intimidate", vec!["R"], vec!["R"], false, "", true),
            ("Intimidate", vec!["R"], vec![], true, "", true),
            ("Intimidate", vec!["R"], vec!["U"], true, "", true),
            (
                "Intimidate",
                vec!["W", "R"],
                vec!["R", "G"],
                false,
                "",
                true,
            ),
            ("Intimidate", vec![], vec![], false, "", false),
            ("Intimidate", vec![], vec!["B"], false, "", false),
            ("", vec!["R"], vec!["U"], false, "Intimidate", true),
            ("Flying, intimidate", vec!["R"], vec![], true, "", false),
            ("Flying, intimidate", vec!["R"], vec![], true, "Reach", true),
        ] {
            let attacker_id = "00000000-0000-4000-8000-00000000e131";
            let blocker_id = "00000000-0000-4000-8000-00000000e132";
            let cards = [
                (attacker_id, text, attacking_colors, false),
                (blocker_id, blocker_text, blocking_colors, artifact),
            ]
            .map(|(id, text, colors, artifact)| {
                let keywords = text.split(", ").filter(|s| !s.is_empty()).map(|s| {
                    if s == "intimidate" { "Intimidate" } else { s }
                }).collect::<Vec<_>>();
                serde_json::json!({
                    "oracle_id": id, "name": id, "layout": "normal", "mana_cost": "{2}",
                    "type_line": if artifact { "Artifact Creature — Construct" } else { "Creature — Soldier" },
                    "oracle_text": text, "colors": colors, "power": "2", "toughness": "2",
                    "keywords": keywords,
                }).to_string()
            }).join("\n");
            let (mut engine, _, mut driver, attacker, blocker) = setup_two_creatures(
                MatchId(*b"intimidate-test1"),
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
}
