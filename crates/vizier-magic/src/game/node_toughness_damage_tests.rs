//! Combat assignment reads the live toughness of the source only.
use super::test_support::{
    Driver, FOREST, assert_recipient_roots, node_fixture_pack, setup_battlefield_with_pack,
};
use crate::{BlockAssignment, MagicCommand};
use vizier_core::{MatchId, PlayerId};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SOURCE: &str = "00000000-0000-4000-8000-00000000cba1";
const OTHER: &str = "00000000-0000-4000-8000-00000000cba2";
const SPELL: &str = "00000000-0000-4000-8000-00000000cba3";

fn pack() -> crate::CardPack {
    node_fixture_pack(&format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Toughness Damage Witness","layout":"normal","type_line":"Creature — Bear","power":"1","toughness":"4","oracle_text":"This creature assigns combat damage equal to its toughness rather than its power."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Ordinary Damage Witness","layout":"normal","type_line":"Creature — Bear","power":"3","toughness":"1","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Toughness Boost Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target creature gets +0/+2 until end of turn."}}"#
        ),
        FOREST, SOURCE, OTHER, SPELL
    ))
}

fn attack(
    engine: &mut crate::MagicEngine,
    driver: &mut Driver,
    attackers: &[vizier_core::ObjectId],
) {
    driver.enter_attack_declaration(engine);
    driver.commit(
        engine,
        A,
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: attackers.to_vec(),
            defender: B,
            bands: Vec::new(),
        },
    );
    driver.pass_window(engine);
}

#[test]
fn attacker_uses_live_toughness_and_other_creature_uses_power() {
    let (mut engine, _, mut driver, attackers, _) =
        setup_battlefield_with_pack(MatchId([111; 16]), pack(), &[SOURCE, OTHER], &[]);
    assert_eq!(
        engine
            .combat_damage_assignment_amount(attackers[0])
            .unwrap()
            .get(),
        4
    );
    assert_eq!(
        engine
            .combat_damage_assignment_amount(attackers[1])
            .unwrap()
            .get(),
        3
    );
    attack(&mut engine, &mut driver, &attackers);
    driver.commit(
        &mut engine,
        B,
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    driver.pass_window(&mut engine);
    assert_eq!(engine.player(B).unwrap().life.get(), 13);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn blocker_assigns_toughness_to_blocked_creature() {
    let (mut engine, _, mut driver, attackers, blockers) =
        setup_battlefield_with_pack(MatchId([112; 16]), pack(), &[OTHER], &[SOURCE]);
    attack(&mut engine, &mut driver, &attackers);
    driver.commit(
        &mut engine,
        B,
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker: blockers[0],
                attacker: attackers[0],
            }],
        },
    );
    driver.pass_window(&mut engine);
    assert!(engine.state.objects().get(attackers[0]).is_none());
    assert!(engine.state.objects().get(blockers[0]).is_some());
    assert_eq!(engine.player(B).unwrap().life.get(), 20);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}
