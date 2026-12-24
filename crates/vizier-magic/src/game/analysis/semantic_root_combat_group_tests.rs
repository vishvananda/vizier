//! Attack costs retain the proposed declaration, not a fabricated stack object.
use std::collections::BTreeMap;
use std::sync::OnceLock;

use super::{projected_view, truth, try_projected_view_with_projection};
use crate::game::analysis::simulation_actions::Context;
use crate::game::test_support::Driver;
use crate::state::ZoneKind;
use crate::{
    CardPack, HypotheticalPosition, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup, SemanticCombatDeclaration, SemanticPendingSubject, SimulationTransition,
    ViewerProjection,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

fn pending(green_count: usize, hidden_twin: bool) -> MagicEngine {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            let source = std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/player-view-combat-land-cost.jsonl"
            ))
            .expect("combat land cost source");
            CardPack::from_json_lines(&source).expect("typed combat land cost pack")
        })
        .clone();
    let hidden = if hidden_twin { "Mountain" } else { "Forest" };
    let mut cards = vec![
        ("Flooded Woodlands", PlayerId(2), ZoneKind::Battlefield),
        ("Tax White Attacker", PlayerId(1), ZoneKind::Battlefield),
        ("Forest", PlayerId(1), ZoneKind::Battlefield),
        ("Forest", PlayerId(1), ZoneKind::Battlefield),
        ("Forest", PlayerId(1), ZoneKind::Battlefield),
        (hidden, PlayerId(1), ZoneKind::Library),
        (hidden, PlayerId(2), ZoneKind::Library),
    ];
    cards.extend(std::iter::repeat_n(
        ("Tax Green Attacker", PlayerId(1), ZoneKind::Battlefield),
        green_count,
    ));
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: cards
            .into_iter()
            .map(|(name, owner, zone)| PuzzleCard {
                definition: pack.id_for_name(name).expect("definition"),
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect(),
    };
    let mut engine =
        MagicEngine::new_puzzle(MatchId([247; 16]), [248; 32], pack, &setup).expect("scene");
    let attackers = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            engine.card_definition(*object).is_some_and(|definition| {
                ["Tax Green Attacker", "Tax White Attacker"]
                    .iter()
                    .any(|name| engine.pack.id_for_name(name) == Some(definition))
            })
        })
        .collect();
    let mut driver = Driver::new();
    driver.enter_attack_declaration(&mut engine);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers,
            defender: PlayerId(2),
            bands: Vec::new(),
        },
        String::new(),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)),
        "{outcome:?}"
    );
    let checkpoint = MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .expect("native combat cost checkpoint");
    assert_eq!(
        checkpoint.serialization_record(),
        engine.serialization_record()
    );
    engine
}

fn graph_and_bindings(
    engine: &MagicEngine,
) -> (crate::PlayerView, BTreeMap<crate::AnalysisHandle, ObjectId>) {
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 31);
    let player = try_projected_view_with_projection(engine, PlayerId(1), &mut projection)
        .expect("combat cost player view");
    let bindings = player
        .recipient()
        .graph()
        .battlefield
        .iter()
        .map(|row| {
            (
                row.handle,
                projection.resolve(row.handle.0).expect("public binding"),
            )
        })
        .collect();
    (player, bindings)
}

#[test]
fn attack_land_cost_roots_preserve_every_payment_without_committing_the_declaration() {
    for count in [1, 2] {
        let engine = pending(count, false);
        let (player, native_bindings) = graph_and_bindings(&engine);
        let graph = player.recipient().graph();
        let choice = graph
            .pending_object_group
            .as_ref()
            .expect("combat cost continuation");
        assert_eq!(choice.subject, SemanticPendingSubject::CombatDeclaration);
        assert_eq!(choice.minimum, u32::try_from(count).unwrap());
        assert_eq!(choice.minimum, choice.maximum);
        assert_eq!(choice.candidates.len(), 3);
        assert!(choice.source.is_none());
        assert!(graph.stack.is_empty());
        let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([249; 16]),
            [250; 32],
            engine.card_pack().clone(),
            graph,
            &truth(&engine, graph),
        )
        .expect("independent combat cost root");
        let checkpoint = MagicEngine::from_serialization_record(
            root.card_pack().clone(),
            root.serialization_record(),
        )
        .expect("independent combat cost checkpoint");
        assert_eq!(
            checkpoint.serialization_record(),
            root.serialization_record()
        );
        let (context, _) = Context::semantic_seed(&root, &bindings, PlayerId(1)).expect("context");
        assert_eq!(
            super::super::export(&root, &context).expect("reexport"),
            *graph
        );
        assert_eq!(
            root.objects_in(root.location(ZoneKind::Battlefield, None))
                .len(),
            count + 5
        );
        assert!(
            root.objects_in(root.location(ZoneKind::Graveyard, Some(PlayerId(1))))
                .is_empty()
        );
        let native = HypotheticalPosition::new(engine.clone(), 31, native_bindings);
        let rebuilt = HypotheticalPosition::new(root, 32, bindings);
        let answers = native.pending_answers(64).expect("native answers");
        assert_eq!(answers.choices.len(), 3);
        assert_eq!(rebuilt.pending_answers(64).expect("root answers"), answers);
        for answer in answers.choices {
            let actual = native
                .fork_after_answer(&answer, 100_000)
                .expect("native payment");
            let restored = rebuilt
                .fork_after_answer(&answer, 100_000)
                .expect("root payment");
            let (
                SimulationTransition::Complete {
                    position: actual, ..
                },
                SimulationTransition::Complete {
                    position: restored, ..
                },
            ) = (actual, restored)
            else {
                panic!("combat payment did not complete");
            };
            assert_eq!(
                restored
                    .engine
                    .objects_in(
                        restored
                            .engine
                            .location(ZoneKind::Graveyard, Some(PlayerId(1)))
                    )
                    .len(),
                count
            );
            assert_eq!(
                restored
                    .engine
                    .semantic_reference_graph(PlayerId(1))
                    .expect("root result"),
                actual
                    .engine
                    .semantic_reference_graph(PlayerId(1))
                    .expect("native result")
            );
        }
    }
}

#[test]
fn attack_land_cost_roots_hide_private_twins_and_reject_forged_declarations_or_groups() {
    let engine = pending(1, false);
    let twin = pending(1, true);
    let player = projected_view(&engine, PlayerId(1));
    let graph = player.recipient().graph();
    assert_eq!(
        graph,
        projected_view(&twin, PlayerId(1)).recipient().graph()
    );
    let opponent = projected_view(&engine, PlayerId(2));
    assert!(opponent.recipient().graph().pending);
    assert!(opponent.recipient().graph().pending_object_group.is_none());
    assert!(opponent.view().object_group.is_none());
    let mut native_forgery = engine.clone();
    let cursor = native_forgery.in_flight.as_mut().unwrap();
    let crate::game::in_flight::InFlightStage::ObjectGroupChoice { minimum, .. } =
        &mut cursor.stage
    else {
        unreachable!()
    };
    *minimum = 0;
    cursor.refresh_hash();
    assert!(native_forgery.validate_in_flight().is_err());
    let white = graph
        .battlefield
        .iter()
        .find(|row| {
            row.representation.card_definition() == engine.pack.id_for_name("Tax White Attacker")
        })
        .expect("white attacker")
        .handle;
    for mutation in 0..11 {
        let mut forged = graph.clone();
        let choice = forged.pending_object_group.as_mut().unwrap();
        match mutation {
            0 => choice.combat_declaration = None,
            1 => choice.decision_player = PlayerId(2),
            2 => choice.minimum = 0,
            3 => choice.source = Some(white),
            4 => {
                choice.candidates.pop();
            }
            5 => choice.candidates[1] = choice.candidates[0],
            6 => {
                let Some(SemanticCombatDeclaration::Attack { attackers, .. }) =
                    &mut choice.combat_declaration
                else {
                    unreachable!()
                };
                *attackers = vec![white];
            }
            7 => {
                let Some(SemanticCombatDeclaration::Attack { defender, .. }) =
                    &mut choice.combat_declaration
                else {
                    unreachable!()
                };
                *defender = PlayerId(99);
            }
            8 => choice.subject = SemanticPendingSubject::ResolutionAbility(white),
            9 => choice.prior.push(crate::SemanticPriorObjectGroup {
                decision_player: PlayerId(1),
                source: None,
                kind: choice.kind,
                minimum: choice.minimum,
                maximum: choice.maximum,
                ordered: false,
                candidates: choice.candidates.clone(),
                selected: choice.candidates[..1].to_vec(),
            }),
            10 => choice.inspected.push(crate::SemanticInspectedCard {
                handle: choice.candidates[0],
                definition: engine.pack.id_for_name("Forest").unwrap(),
                owner: PlayerId(1),
                depth: None,
                perpetual: Vec::new(),
            }),
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph_with_bindings(
                MatchId([251; 16]),
                [252; 32],
                engine.card_pack().clone(),
                &forged,
                &truth(&engine, &forged),
            )
            .is_err(),
            "forgery {mutation}"
        );
    }
}
