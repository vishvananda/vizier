//! Public pile choices rebuild before any random assignment is performed.

use super::{choice_futures::every_answer, projected_view, truth};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::InFlightStage;
use crate::game::test_support::Driver;
use crate::state::{CombatStage, ZoneKind};
use crate::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SemanticEffectHandle, SemanticObjectChoiceOrigin, SemanticPendingSubject,
};
use std::sync::OnceLock;
use vizier_core::{MatchId, ObjectId, PlayerId};

const ATTACKER: PlayerId = PlayerId(1);
const DEFENDER: PlayerId = PlayerId(2);

fn pending(twin: bool) -> (MagicEngine, Driver) {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            let source = std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/player-view-random-block-piles.jsonl"
            ))
            .unwrap();
            CardPack::from_json_lines(&source).unwrap()
        })
        .clone();
    let hidden = if twin { "Island" } else { "Forest" };
    let mut rows = vec![
        ("Camouflage", ATTACKER, ZoneKind::Hand),
        ("Forest", ATTACKER, ZoneKind::Battlefield),
        ("Grizzly Bears", ATTACKER, ZoneKind::Battlefield),
        ("Grizzly Bears", ATTACKER, ZoneKind::Battlefield),
        ("Grizzly Bears", DEFENDER, ZoneKind::Battlefield),
        ("Grizzly Bears", DEFENDER, ZoneKind::Battlefield),
        (hidden, ATTACKER, ZoneKind::Hand),
    ];
    for player in [ATTACKER, DEFENDER] {
        rows.extend(std::iter::repeat_n((hidden, player, ZoneKind::Library), 6));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([241; 16]),
        [242; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: rows
                .into_iter()
                .enumerate()
                .map(|(index, (name, owner, zone))| PuzzleCard {
                    definition: pack.id_for_name(name).unwrap(),
                    owner,
                    zone,
                    tapped: false,
                    // Distinct blocker facts keep both answers observable.
                    plus_one_counters: u32::from(index == 5),
                    attached_to: None,
                })
                .collect(),
        },
    )
    .unwrap();
    let attackers = engine
        .creatures()
        .into_iter()
        .filter(|object| engine.controller(*object) == Some(ATTACKER))
        .collect();
    let mut driver = Driver::new();
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        ATTACKER,
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers,
            defender: DEFENDER,
            bands: Vec::new(),
        },
    );
    let activation = engine.available_mana_abilities(ATTACKER)[0];
    driver.commit(
        &mut engine,
        ATTACKER,
        MagicCommand::ActivateManaAbility { activation },
    );
    let camouflage = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(ATTACKER)))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == pack.id_for_name("Camouflage"))
        .unwrap();
    driver.commit(
        &mut engine,
        ATTACKER,
        MagicCommand::CastSpell { object: camouflage },
    );
    driver.pass_window(&mut engine);
    for _ in 0..2 {
        let outcome = driver.pass_holder(&mut engine);
        if matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)) {
            engine.validate_in_flight().unwrap();
            return (engine, driver);
        }
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    panic!("random blocking piles not reached");
}

fn answer(engine: &mut MagicEngine, driver: &mut Driver, object: Option<ObjectId>) {
    let choice = engine.pending_object_choice_decision().unwrap();
    let command = object.map_or_else(|| choice.cancel(), |object| choice.choose(object).unwrap());
    driver.checkpoint(engine);
    let outcome = driver.submit(engine, DEFENDER, command, String::new());
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
        ),
        "{outcome:?}"
    );
    driver.checkpoint(engine);
}

#[test]
fn random_block_pile_roots_preserve_public_prefix_and_checkpoint_futures() {
    let (mut native, mut driver) = pending(false);
    let graph = projected_view(&native, DEFENDER)
        .recipient()
        .graph()
        .clone();
    let choice = graph.pending_object_choice.as_ref().unwrap();
    assert!(matches!(
        choice.subject,
        SemanticPendingSubject::SpecialAction(_)
    ));
    assert_eq!(choice.origin, SemanticObjectChoiceOrigin::Direct);
    assert_eq!(choice.candidates.len(), 2);
    assert!(choice.chosen.is_empty());
    every_answer(&native, DEFENDER, 3);
    let first = native.pending_object_choice_decision().unwrap().candidates[0];
    answer(&mut native, &mut driver, Some(first));
    every_answer(&native, DEFENDER, 2);
    answer(&mut native, &mut driver, None);
    let graph = projected_view(&native, DEFENDER)
        .recipient()
        .graph()
        .clone();
    assert_eq!(
        graph.pending_object_choice.as_ref().unwrap().chosen.len(),
        2
    );
    let before = native.rules_query().rng_snapshot();
    let (mut root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([243; 16]),
        [244; 32],
        native.pack.clone(),
        &graph,
        &truth(&native, &graph),
    )
    .unwrap();
    assert_eq!(native.rules_query().rng_snapshot(), before);
    let root_before = root.rules_query().rng_snapshot();
    let (context, _) = Context::semantic_seed(&root, &bindings, DEFENDER).unwrap();
    assert_eq!(super::super::export(&root, &context).unwrap(), graph);
    assert_eq!(root.rules_query().rng_snapshot(), root_before);
    let mut root_driver = Driver::new();
    root_driver.next_command = root.in_flight.as_ref().unwrap().meta.command_id.0;
    // Different hypotheses own different random streams. Both must accept
    // this same public prefix and assign each pile once through production.
    for (engine, driver) in [(&mut native, &mut driver), (&mut root, &mut root_driver)] {
        let second = engine.pending_object_choice_decision().unwrap().candidates[0];
        answer(engine, driver, Some(second));
        assert!(
            engine
                .pending_object_choice_decision()
                .unwrap()
                .candidates
                .is_empty()
        );
        answer(engine, driver, None);
        assert!(engine.in_flight.is_none());
        let combat = engine.active_flow().combat.as_ref().unwrap();
        assert_eq!(combat.stage, CombatStage::BlockersDeclared);
        assert_eq!(combat.blockers.len(), 2);
        assert!(
            combat
                .blockers
                .iter()
                .all(|blocker| blocker.attackers.len() == 1)
        );
        assert_ne!(combat.blockers[0].attackers, combat.blockers[1].attackers);
    }
}

#[test]
fn random_block_piles_reject_forged_effects_and_illegal_prefixes() {
    let (engine, _) = pending(false);
    let graph = projected_view(&engine, DEFENDER)
        .recipient()
        .graph()
        .clone();
    let blockers = graph
        .pending_object_choice
        .as_ref()
        .unwrap()
        .candidates
        .clone();
    let attackers = graph
        .combat
        .as_ref()
        .unwrap()
        .attackers
        .iter()
        .map(|attacker| attacker.attacker)
        .collect::<Vec<_>>();
    for mutation in 0..10 {
        let mut forged = graph.clone();
        let choice = forged.pending_object_choice.as_mut().unwrap();
        match mutation {
            0 => {
                choice.subject =
                    SemanticPendingSubject::SpecialAction(SemanticEffectHandle(u64::MAX));
            }
            1 => choice.subject = SemanticPendingSubject::ResolutionAbility(blockers[0]),
            2 => {
                choice.candidates.pop();
            }
            3 => choice.chosen = vec![blockers[0], blockers[0]],
            4 => choice.chosen = vec![attackers[1]],
            5 => choice.chosen = vec![blockers[0], attackers[0], blockers[0]],
            6 => choice.chosen = attackers.clone(),
            7 => choice.origin = SemanticObjectChoiceOrigin::EvaluatedSource,
            8 => choice.command_player = ATTACKER,
            9 => choice.decision_player = ATTACKER,
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([243; 16]),
                [244; 32],
                engine.pack.clone(),
                &forged,
                &truth(&engine, &graph),
            )
            .is_err(),
            "forgery {mutation}"
        );
    }
    let native = engine.pending_object_choice_decision().unwrap().candidates;
    let wrong_separator = engine.active_flow().combat.as_ref().unwrap().attackers[1].attacker;
    for (chosen, candidates) in [
        (vec![native[0], native[0]], vec![native[1]]),
        (vec![wrong_separator], native.clone()),
    ] {
        let mut record = engine.serialization_record();
        let cursor = record.in_flight.as_mut().unwrap();
        cursor.stage = InFlightStage::ObjectChoice { candidates, chosen };
        cursor.refresh_hash();
        assert!(MagicEngine::from_serialization_record(engine.pack.clone(), record).is_err());
    }
}

#[test]
fn random_block_pile_prefixes_keep_other_hands_and_libraries_private() {
    let (first, _) = pending(false);
    let (second, _) = pending(true);
    assert_eq!(
        projected_view(&first, DEFENDER),
        projected_view(&second, DEFENDER)
    );
    let foreign = projected_view(&first, ATTACKER);
    assert!(foreign.recipient().graph().pending_object_choice.is_none());
    assert_eq!(
        foreign
            .recipient()
            .graph()
            .decision_control
            .unwrap()
            .authority,
        DEFENDER
    );
}
