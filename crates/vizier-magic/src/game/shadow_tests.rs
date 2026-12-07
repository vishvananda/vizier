use vizier_core::{MatchId, PlayerId};

use super::test_support::{CARDS, declare_attack, setup_two_creatures};
use super::{BlockAssignment, CommandRejection, MagicCommand, VisibleActionKind};

const SHADOW: &str = "00000000-0000-4000-8000-00000000ad11";
const ORDINARY: &str = "00000000-0000-4000-8000-00000000ad12";
const FLYING_SHADOW: &str = "00000000-0000-4000-8000-00000000ad13";
const REACH: &str = "00000000-0000-4000-8000-00000000ad14";

pub(crate) fn shadow_blocking_is_symmetric_and_respects_other_restrictions() {
    let cards = format!(
        "{CARDS}\n{}\n{}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000ad11","name":"Generic Shadow","layout":"normal","mana_cost":"{0}","type_line":"Creature — Scout","oracle_text":"Shadow","keywords":["Shadow"],"power":"2","toughness":"4"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000ad12","name":"Generic Ordinary","layout":"normal","mana_cost":"{0}","type_line":"Creature — Scout","oracle_text":"","power":"2","toughness":"4"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000ad13","name":"Generic Flying Shadow","layout":"normal","mana_cost":"{0}","type_line":"Creature — Scout","oracle_text":"Flying, shadow","keywords":["Flying","Shadow"],"power":"2","toughness":"4"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000ad14","name":"Generic Reach Artifact","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Scout","oracle_text":"Reach","keywords":["Reach"],"power":"2","toughness":"4"}"#,
    );
    for (attacking, blocking, legal) in [
        (SHADOW, ORDINARY, false),
        (ORDINARY, SHADOW, false),
        (SHADOW, SHADOW, true),
        (ORDINARY, ORDINARY, true),
        (FLYING_SHADOW, SHADOW, false),
        (SHADOW, FLYING_SHADOW, true),
        (SHADOW, REACH, false),
    ] {
        let (mut engine, _, mut driver, attacker, blocker) =
            setup_two_creatures(MatchId(*b"shadow-block-001"), &cards, attacking, blocking);
        declare_attack(&mut engine, &mut driver, attacker);
        let view = engine.project(PlayerId(2));
        let preview = view
            .actions
            .iter()
            .find(|action| action.kind == VisibleActionKind::DeclareBlockers)
            .and_then(|action| action.preview.as_ref())
            .expect("block preview");
        assert_eq!(
            preview
                .blocks
                .iter()
                .any(|option| !option.groups.is_empty()),
            legal
        );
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
