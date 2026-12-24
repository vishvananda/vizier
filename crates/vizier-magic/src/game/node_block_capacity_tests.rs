//! Additional block capacity remains a source ability and composes with combat rules.
use super::test_support::{
    Driver, FOREST, assert_recipient_roots, node_fixture_pack, setup_battlefield_with_pack,
};
use crate::{BlockAssignment, CommandRejection, MagicCommand};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ATTACKER: &str = "00000000-0000-4000-8000-00000000cb72";
const FLYER: &str = "00000000-0000-4000-8000-00000000cb73";
const BLOCKER: &str = "00000000-0000-4000-8000-00000000cb71";
const ORDINARY: &str = "00000000-0000-4000-8000-00000000cb75";

fn pack() -> crate::CardPack {
    let cards = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Ground Witness","layout":"normal","type_line":"Creature — Bear","power":"1","toughness":"5","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Flying Witness","layout":"normal","type_line":"Creature — Bird","power":"1","toughness":"5","oracle_text":"Flying","keywords":["Flying"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Block Capacity Witness","layout":"normal","type_line":"Creature — Bear","power":"2","toughness":"5","oracle_text":"This creature can block an additional creature each combat."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Ordinary Witness","layout":"normal","type_line":"Creature — Bear","power":"2","toughness":"5","oracle_text":""}}"#
        ),
        FOREST, ATTACKER, FLYER, BLOCKER, ORDINARY
    );
    node_fixture_pack(&cards)
}

fn setup(
    attackers: &[&'static str],
    blockers: &[&'static str],
) -> (
    crate::MagicEngine,
    Driver,
    Vec<vizier_core::ObjectId>,
    Vec<vizier_core::ObjectId>,
) {
    let (engine, _, driver, attackers, blockers) =
        setup_battlefield_with_pack(MatchId([110; 16]), pack(), attackers, blockers);
    (engine, driver, attackers, blockers)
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

fn blocks(blocker: vizier_core::ObjectId, attackers: &[vizier_core::ObjectId]) -> MagicCommand {
    MagicCommand::DeclareBlockers {
        blocks: attackers
            .iter()
            .map(|attacker| BlockAssignment {
                blocker,
                attacker: *attacker,
            })
            .collect(),
    }
}

#[test]
fn additional_capacity_has_exact_limit_and_does_not_apply_to_other_creatures() {
    let (mut engine, mut driver, attackers, blockers) =
        setup(&[ATTACKER, ATTACKER, ATTACKER], &[BLOCKER, ORDINARY]);
    assert_eq!(engine.block_capacity(blockers[0]), 2);
    assert_eq!(engine.block_capacity(blockers[1]), 1);
    attack(&mut engine, &mut driver, &attackers);
    driver.rejected(
        &mut engine,
        B,
        blocks(blockers[0], &attackers),
        CommandRejection::IllegalBlocker,
    );
    driver.rejected(
        &mut engine,
        B,
        blocks(blockers[1], &attackers[..2]),
        CommandRejection::IllegalBlocker,
    );
    driver.commit(&mut engine, B, blocks(blockers[0], &attackers[..2]));
    let combat = engine.active_flow().combat.as_ref().unwrap();
    assert_eq!(combat.blockers[0].attackers, attackers[..2]);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn additional_capacity_does_not_bypass_flying() {
    let (mut engine, mut driver, attackers, blockers) =
        setup(&[ATTACKER, ATTACKER, FLYER], &[BLOCKER]);
    attack(&mut engine, &mut driver, &attackers);
    driver.rejected(
        &mut engine,
        B,
        blocks(blockers[0], &attackers[1..]),
        CommandRejection::IllegalBlocker,
    );
    driver.commit(&mut engine, B, blocks(blockers[0], &attackers[..2]));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn capacity_disappears_with_ability_loss_and_returns_after_expiry() {
    use crate::state::{
        AffectedSetPolicy, ContinuousEffect, ContinuousLayer, Duration, EffectKind, EffectState,
        LayerPart, MagicEventKind, ObjectReference, RuleTag, RulesSource, TurnIdRef, TypedValue,
    };
    let (mut engine, mut driver, _, blockers) = setup(&[ATTACKER], &[BLOCKER, ORDINARY]);
    driver.enter_main(&mut engine);
    let blocker = blockers[0];
    assert_eq!(engine.block_capacity(blocker), 2);
    assert_eq!(engine.block_capacity(blockers[1]), 1);
    let ability = engine.current_characteristics(blocker).unwrap().abilities[0];
    let program = engine
        .card_pack()
        .catalog()
        .ability(ability)
        .unwrap()
        .programs
        .continuous[0];
    let effect = EffectState {
        id: engine.state.effects().next_ids_with_limit(1, 1024).unwrap()[0],
        game: engine.state.root_game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Rule(RuleTag(998)),
        controller: Some(A),
        created_at: engine.state.next_timestamp,
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program,
        kind: EffectKind::Continuous(ContinuousEffect {
            affected: AffectedSetPolicy::Locked(vec![ObjectReference::Live(blocker)]),
            duration_conditions: Vec::new(),
            parts: vec![LayerPart {
                layer: ContinuousLayer::Ability,
                operation: super::licid::REMOVE_ABILITY,
                capture_range: 0..1,
                timestamp: engine.state.next_timestamp,
                depends_on: Vec::new(),
                reads: Vec::new(),
                writes: Vec::new(),
            }],
        }),
        captured: vec![TypedValue::AbilityDefinition(ability)],
    };
    let outcome = engine.commit(
        driver.meta(&engine, A),
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::EffectCreated(Box::new(effect))],
    );
    assert!(
        matches!(outcome, crate::MagicOutcome::Committed(_)),
        "{outcome:?}"
    );
    driver.next_command += 1;
    assert_eq!(engine.block_capacity(blocker), 1);
    assert_eq!(engine.block_capacity(blockers[1]), 1);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.finish_turn(&mut engine);
    assert_eq!(engine.block_capacity(blocker), 2);
    assert_eq!(engine.block_capacity(blockers[1]), 1);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}
