use super::*;
use crate::game::{
    MagicCommand,
    test_support::{self, Driver},
};
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::MatchId;

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn declared(nonempty: bool) -> (MagicEngine, Driver, Vec<vizier_core::ObjectId>) {
    let (mut engine, _, mut driver, attackers, _) = test_support::setup_battlefield(
        MatchId([201; 16]),
        test_support::CARDS,
        &[test_support::BEARS],
        &[test_support::BEARS],
    );
    driver.enter_attack_declaration(&mut engine);
    assert!(!allows(&engine, B));
    driver.commit(
        &mut engine,
        A,
        MagicCommand::DeclareAttackers {
            attackers: if nonempty {
                attackers.clone()
            } else {
                Vec::new()
            },
            defender: B,
            attacker_defenders: Vec::new(),
            bands: Vec::new(),
        },
    );
    (engine, driver, attackers)
}

pub(in crate::game) fn attacked_history_survives_departure_checkpoint_and_both_recipient_roots() {
    wire::attacked_spell_views_and_issued_payment_round_trip();
    let (mut engine, mut driver, attackers) = declared(true);
    assert!(allows(&engine, B));
    assert!(!allows(&engine, A));
    test_support::move_to_zone(
        &mut engine,
        attackers[0],
        ZoneKind::Graveyard,
        Some(A),
        ObjectRole::ZoneCard,
        driver.next_command,
    );
    driver.next_command += 1;
    assert!(
        engine
            .active_flow()
            .combat
            .as_ref()
            .unwrap()
            .attackers
            .is_empty()
    );
    assert!(allows(&engine, B));
    driver.checkpoint(&engine);
    for viewer in [A, B] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();

        let mut hypothesis = crate::SemanticRootHypothesis {
            rights: engine.recipient_hidden_rights(viewer).unwrap(),
            ..crate::SemanticRootHypothesis::default()
        };
        for player in [A, B] {
            let (library, hand) = engine.hidden_zone_cards(player);
            hypothesis.libraries.insert(player, library);
            hypothesis.hands.insert(player, hand);
        }
        for snapshot in &graph.snapshots {
            if matches!(
                snapshot.incarnation,
                crate::SemanticIncarnation::Departed(_)
            ) {
                let definition = snapshot.representation.card_definition().unwrap();
                let successor = graph
                    .zones
                    .iter()
                    .flat_map(|zone| &zone.cards)
                    .find(|row| {
                        row.owner == snapshot.owner
                            && row.representation.card_definition() == Some(definition)
                    })
                    .unwrap();
                hypothesis
                    .successors
                    .insert(snapshot.handle, successor.handle);
            }
        }
        let root = MagicEngine::from_semantic_graph(
            MatchId([202; 16]),
            [202; 32],
            engine.pack.clone(),
            &graph,
            &hypothesis,
        )
        .unwrap();
        assert!(allows(&root, B));
        assert!(!allows(&root, A));
    }
    driver.pass_window(&mut engine);
    assert!(!allows(&engine, B));
    driver.finish_turn(&mut engine);
    assert!(
        engine
            .player(B)
            .unwrap()
            .designations
            .iter()
            .all(|d| d.kind != ATTACKED_DESIGNATION)
    );
    driver.enter_main(&mut engine);
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        B,
        MagicCommand::DeclareAttackers {
            attackers: Vec::new(),
            defender: A,
            attacker_defenders: Vec::new(),
            bands: Vec::new(),
        },
    );
    assert!(!allows(&engine, A));
    assert!(!allows(&engine, B));
}

pub(in crate::game) fn empty_attack_and_planeswalker_defender_do_not_attack_the_player() {
    let (engine, _, _) = declared(false);
    assert!(!allows(&engine, A));
    assert!(!allows(&engine, B));
    let (engine, _, attackers) = declared(true);
    let mut combat = engine.active_flow().combat.clone().unwrap();
    combat.attackers[0].declared_defender =
        DefenderRef::Planeswalker(crate::state::ObjectReference::Live(attackers[0]));
    assert!(record(&engine, &combat).is_empty());
    combat.attackers[0].declared_defender =
        DefenderRef::Battle(crate::state::ObjectReference::Live(attackers[0]));
    assert!(record(&engine, &combat).is_empty());
}

#[path = "combat_casting_wire_tests.rs"]
mod wire;

#[test]
fn attacked_history_keeps_monarch_and_expires_independently() {
    assert_ne!(ATTACKED_DESIGNATION, crate::state::MONARCH_DESIGNATION);
    let (mut engine, _, _) = declared(true);
    let monarch = DesignationState {
        id: DesignationOccurrenceId(u64::MAX),
        kind: crate::state::MONARCH_DESIGNATION,
        slot: 0,
        value: TypedValue::Bool(true),
        source: RulesSource::Rule(RuleTag(722_000)),
        created_at: engine.state.next_timestamp,
        duration: Duration::Permanent,
    };
    let game = engine.state.active_game_id();
    let player = engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&B)
        .unwrap();
    player.designations.push(monarch.clone());
    assert!(allows(&engine, B));
    let records = &engine.player(B).unwrap().designations;
    let after = vizier_engine::designation_expiration::expired_designations(records, |record| {
        record.kind == ATTACKED_DESIGNATION
    })
    .unwrap();
    assert_eq!(after, vec![monarch]);
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&B)
        .unwrap()
        .designations = after;
    assert!(!allows(&engine, B));
}
