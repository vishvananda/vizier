use super::test_support::{CARDS, declare_attack, setup_two_creatures};
use super::{BlockAssignment, CommandRejection, MagicCommand, VisibleActionKind};
use vizier_core::{MatchId, PlayerId};

pub(super) fn flying_only_block_restriction_matches_preview_and_command() {
    for (attacker_text, blocker_text, allowed) in [
        (
            "Flying",
            "Reach\nThis creature can block only creatures with flying.",
            true,
        ),
        (
            "Flying",
            "Flying\nThis creature can block only creatures with flying.",
            true,
        ),
        (
            "",
            "Reach\nThis creature can block only creatures with flying.",
            false,
        ),
        (
            "Reach",
            "Flying\nThis creature can block only creatures with flying.",
            false,
        ),
        (
            "Flying",
            "This creature can block only creatures with flying.",
            false,
        ),
        ("", "Reach", true),
    ] {
        let mut cards = CARDS.to_owned();
        for (id, name, text) in [
            (
                "00000000-0000-4000-8000-00000000f101",
                "Generic Attacker",
                attacker_text,
            ),
            (
                "00000000-0000-4000-8000-00000000f102",
                "Generic Blocker",
                blocker_text,
            ),
        ] {
            cards.push('\n');
            cards.push_str(&serde_json::json!({
                "oracle_id": id, "name": name, "layout": "normal", "mana_cost": "{2}",
                "type_line": "Creature", "oracle_text": text, "power": "2", "toughness": "3",
                "keywords": text.lines().filter(|line| matches!(*line, "Flying" | "Reach")).collect::<Vec<_>>()
            }).to_string());
        }
        let (mut engine, _, mut driver, attacker, blocker) = setup_two_creatures(
            MatchId(*b"flying-only-test"),
            &cards,
            "00000000-0000-4000-8000-00000000f101",
            "00000000-0000-4000-8000-00000000f102",
        );
        declare_attack(&mut engine, &mut driver, attacker);
        let view = engine.project(PlayerId(2));
        let preview = view
            .actions
            .iter()
            .find(|a| a.kind == VisibleActionKind::DeclareBlockers)
            .and_then(|a| a.preview.as_ref())
            .expect("block preview");
        assert_eq!(
            preview
                .blocks
                .iter()
                .any(|option| !option.groups.is_empty()),
            allowed,
            "attacker {attacker_text:?}, blocker {blocker_text:?}"
        );
        let command = MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        };
        if allowed {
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
