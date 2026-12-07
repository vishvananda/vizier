use super::*;

const COLOR_POWER_BLOCKER: &str = "00000000-0000-4000-8000-00000000f601";
const WHITE_TWO_ATTACKER: &str = "00000000-0000-4000-8000-00000000f602";
const WHITE_ONE_ATTACKER: &str = "00000000-0000-4000-8000-00000000f603";
const RED_TWO_ATTACKER: &str = "00000000-0000-4000-8000-00000000f604";

fn cards() -> String {
    format!(
        "{CARDS}\n{}\n{}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f601","name":"Color Power Blocker","layout":"normal","mana_cost":"{2}{R}","type_line":"Creature — Orc","oracle_text":"This creature can't block white creatures with power 2 or greater.","power":"2","toughness":"2","colors":["R"],"keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f602","name":"White Two Attacker","layout":"normal","mana_cost":"{2}{W}","type_line":"Creature — Soldier","oracle_text":"","power":"2","toughness":"2","colors":["W"],"keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f603","name":"White One Attacker","layout":"normal","mana_cost":"{W}","type_line":"Creature — Soldier","oracle_text":"","power":"1","toughness":"1","colors":["W"],"keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f604","name":"Red Two Attacker","layout":"normal","mana_cost":"{2}{R}","type_line":"Creature — Goblin","oracle_text":"","power":"2","toughness":"2","colors":["R"],"keywords":[]}"#,
    )
}

fn assert_block_legality(oracle: &'static str, expected_legal: bool, id: [u8; 16]) {
    let (mut engine, _, mut driver, attacker, blocker) =
        setup_two_creatures(MatchId(id), &cards(), oracle, COLOR_POWER_BLOCKER);
    declare_attack(&mut engine, &mut driver, attacker);
    let command = MagicCommand::DeclareBlockers {
        blocks: vec![BlockAssignment { blocker, attacker }],
    };
    if expected_legal {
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

pub(super) fn assert_color_scoped_block_power_restriction_checks_color_and_threshold() {
    assert_block_legality(WHITE_TWO_ATTACKER, false, *b"color-power-01__");
    assert_block_legality(WHITE_ONE_ATTACKER, true, *b"color-power-02__");
    assert_block_legality(RED_TWO_ATTACKER, true, *b"color-power-03__");
}
