use super::*;

const ATTACKER: &str = "00000000-0000-4000-8000-00000000f711";
const BLOCKER: &str = "00000000-0000-4000-8000-00000000f712";

fn assert_block_legality(threshold: i64, base_power: i64, counters: i64, expected: bool) {
    let attacker = serde_json::json!({
        "oracle_id": ATTACKER, "name": "Generic Power Evasive", "layout": "normal",
        "mana_cost": "{2}", "type_line": "Creature", "power": "1", "toughness": "5",
        "oracle_text": format!("This creature can't be blocked by creatures with power {threshold} or less.")
    });
    let blocker = serde_json::json!({
        "oracle_id": BLOCKER, "name": "Generic Power Blocker", "layout": "normal",
        "mana_cost": "{2}", "type_line": "Artifact Creature", "oracle_text": "Reach",
        "keywords": ["Reach"], "power": base_power.to_string(), "toughness": "9"
    });
    let cards = format!("{CARDS}\n{attacker}\n{blocker}");
    let (mut engine, _, mut driver, attacker, blocker) =
        setup_two_creatures(MatchId(*b"power-at-most-01"), &cards, ATTACKER, BLOCKER);
    if counters != 0 {
        let mut changes = Vec::new();
        super::super::source_counter::change_target(
            &engine,
            &crate::state::TargetRef::Object(blocker),
            vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag(),
            counters,
            &mut changes,
        )
        .unwrap();
        let outcome = engine.commit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(0),
                actor: ActorId(101),
                player: PlayerId(2),
                base_revision: engine.state.revision,
                origin: crate::CommandOrigin::System,
            },
            RulesSource::Rule(RuleTag(122)),
            changes,
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        driver.checkpoint(&engine);
    }
    declare_attack(&mut engine, &mut driver, attacker);
    let command = MagicCommand::DeclareBlockers {
        blocks: vec![BlockAssignment { blocker, attacker }],
    };
    if expected {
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

pub(super) fn blockers_at_or_below_each_threshold_are_rejected_and_above_are_legal() {
    for threshold in [1, 2, 3] {
        for power in [threshold - 1, threshold, threshold + 1] {
            assert_block_legality(threshold, power, 0, power > threshold);
        }
    }
    assert_block_legality(2, -1, 0, false);
}

pub(super) fn blocker_power_uses_current_characteristics_after_counters() {
    assert_block_legality(2, 1, 1, false);
    assert_block_legality(2, 1, 2, true);
}
