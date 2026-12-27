//! Native delayed producers retain public choices and exact card bindings.
use std::sync::OnceLock;

use super::{projected_view, try_projected_view};
use crate::game::analysis::simulation_actions::Context;
use crate::game::test_support::{Driver, oracle_fixture_pack};
use crate::state::ZoneKind;
use crate::{CardPack, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

#[derive(Clone, Copy, Debug)]
enum Scene {
    Choice,
    SpellCast,
    FaceDown,
}

fn truth(
    engine: &MagicEngine,
    graph: &crate::SemanticReferenceGraph,
) -> crate::SemanticRootHypothesis {
    let mut hypothesis = super::truth(engine, graph);
    // The departed-source scene has exactly one such physical card, now in
    // this recipient's known hand. This is fixture truth, not export lineage.
    for snapshot in &graph.snapshots {
        if snapshot.owner == graph.viewer
            && matches!(
                snapshot.incarnation,
                crate::SemanticIncarnation::Departed(_)
            )
            && !hypothesis.successors.contains_key(&snapshot.handle)
        {
            let cards = graph
                .recipient_hand
                .iter()
                .filter(|card| Some(card.definition) == snapshot.representation.card_definition())
                .collect::<Vec<_>>();
            if let [card] = cards.as_slice() {
                hypothesis.successors.insert(snapshot.handle, card.handle);
            }
        }
    }
    for row in graph.zones.iter().flat_map(|zone| &zone.cards) {
        if matches!(
            row.representation,
            crate::SemanticRowRepresentation::OpaqueFaceDown(_)
        ) {
            let exile = engine.objects_in(engine.location(ZoneKind::Exile, None));
            assert_eq!(
                exile.len(),
                1,
                "one opaque physical assignment in this scene"
            );
            hypothesis
                .opaque_cards
                .insert(row.handle, engine.card_definition(exile[0]).unwrap());
        }
    }
    hypothesis
}

fn produced(scene: Scene, twin: bool) -> MagicEngine {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            oracle_fixture_pack(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/player-view-scheduled-choice.jsonl"
            )))
        })
        .clone();
    let name = match scene {
        Scene::Choice => "Barbarian Guides",
        Scene::SpellCast => "Mountain Titan",
        Scene::FaceDown => "Necropotence",
    };
    let hidden = if twin { "Mountain" } else { "Forest" };
    let mut rows = vec![
        (name, PlayerId(1), ZoneKind::Battlefield),
        ("Exile Free Spell", PlayerId(1), ZoneKind::Battlefield),
        ("Schedule Black Spell", PlayerId(1), ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n(
        ("Mountain", PlayerId(1), ZoneKind::Battlefield),
        6,
    ));
    for player in [PlayerId(1), PlayerId(2)] {
        rows.extend(std::iter::repeat_n((hidden, player, ZoneKind::Library), 6));
    }
    // Both recipients may see their own hand; the twins vary libraries only.
    rows.push(("Forest", PlayerId(2), ZoneKind::Hand));
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: rows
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
        MagicEngine::new_puzzle(MatchId([231; 16]), [232; 32], pack, &setup).expect("scene");
    let mut driver = Driver::new();
    for activation in engine.available_mana_abilities(PlayerId(1)) {
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateManaAbility { activation },
        );
    }
    let object = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == engine.pack.id_for_name(name))
        .expect("source");
    let activation = crate::AbilityActivation {
        source: object,
        ability_ordinal: if matches!(scene, Scene::FaceDown) {
            2
        } else {
            0
        },
    };
    if matches!(scene, Scene::Choice) {
        let target = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .find(|object| {
                engine.card_definition(*object) == engine.pack.id_for_name("Exile Free Spell")
            })
            .expect("target");
        let MagicOutcome::Suspended(choice) = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility { activation },
            String::new(),
        ) else {
            panic!("target choice");
        };
        driver.commit(
            &mut engine,
            PlayerId(1),
            choice.choose_single(crate::Target::Object(target)).unwrap(),
        );
        let mut answered = false;
        for _ in 0..5 {
            if let Some(choice) = engine.pending_value_decision() {
                driver.next_command = engine
                    .pending_command_id()
                    .expect("retained choice command")
                    .0;
                driver.commit(
                    &mut engine,
                    PlayerId(1),
                    MagicCommand::ChooseValue {
                        decision_id: choice.id,
                        decision_revision: choice.expected_revision,
                        value: crate::state::DecisionValue::LandType(
                            vizier_content_magic::LandType::Mountain,
                        ),
                    },
                );
                answered = true;
                break;
            }
            driver.pass_holder(&mut engine);
        }
        assert!(answered, "land type choice");
    } else {
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility { activation },
        );
        driver.resolve(&mut engine);
    }
    engine
}

fn round_trip(scene: Scene) {
    let engine = produced(scene, false);
    let before = engine.serialization_record();
    for viewer in [PlayerId(1), PlayerId(2)] {
        let player = try_projected_view(&engine, viewer).unwrap_or_else(|error| {
            panic!(
                "{scene:?}: {error:?}; effects={:#?}",
                engine.state.effects().iter().collect::<Vec<_>>()
            )
        });
        let graph = player.recipient().graph();
        assert!(!graph.effects.is_empty(), "native schedule produced");
        let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([233; 16]),
            [234; 32],
            engine.card_pack().clone(),
            graph,
            &truth(&engine, graph),
        )
        .expect("independent schedule root");
        let checkpoint = MagicEngine::from_serialization_record(
            root.card_pack().clone(),
            root.serialization_record(),
        )
        .expect("checkpoint");
        assert_eq!(
            checkpoint.serialization_record(),
            root.serialization_record()
        );
        let (context, _) = Context::semantic_seed(&root, &bindings, viewer).expect("context");
        assert_eq!(
            super::super::export(&root, &context).expect("reexport"),
            *graph
        );
        let facts = crate::RecipientPaymentFacts::from_view(
            engine.card_pack(),
            graph,
            player.recipient().knowledge(),
            player.recipient().rights(),
        )
        .expect("cost facts without a private deck");
        let (cost, _) = MagicEngine::from_payment_facts_with_bindings(
            MatchId([233; 16]),
            [234; 32],
            engine.card_pack().clone(),
            graph,
            &facts,
        )
        .expect("cost-only root");
        assert_eq!(cost.state.effects().len(), graph.effects.len());
    }
    assert_eq!(
        engine.serialization_record(),
        before,
        "projection does not mutate native provenance"
    );
}

#[test]
fn scheduled_land_type_choice_rebuilds_both_recipient_roots() {
    round_trip(Scene::Choice);
}

#[test]
fn delayed_spell_cast_registration_rebuilds_both_recipient_roots() {
    round_trip(Scene::SpellCast);
}

#[test]
fn repeated_spell_cast_schedules_rebuild_their_trigger_order_after_departure() {
    for departed in [false, true] {
        let mut engine = produced(Scene::SpellCast, false);
        let source = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .find(|object| {
                engine.card_definition(*object) == engine.pack.id_for_name("Mountain Titan")
            })
            .unwrap();
        let mut driver = Driver::new();
        driver.next_command = 100;
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        );
        driver.resolve(&mut engine);
        if departed {
            crate::game::test_support::move_to_zone(
                &mut engine,
                source,
                ZoneKind::Hand,
                Some(PlayerId(1)),
                crate::state::ObjectRole::ZoneCard,
                900,
            );
            driver.next_command = 901;
        }
        let spell = engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .iter()
            .copied()
            .find(|object| {
                engine.card_definition(*object) == engine.pack.id_for_name("Schedule Black Spell")
            })
            .unwrap();
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: spell },
        );
        assert!(
            engine.pending_trigger_order_decision().is_some(),
            "two registered occurrences"
        );
        for trigger in &engine.active_flow().pending_triggers {
            let crate::state::PendingTriggerOrigin::Card { ability, .. } = trigger.origin else {
                panic!("card trigger")
            };
            let definition = engine.pack.catalog().ability(ability).unwrap();
            assert!(
                crate::game::trigger_capture_schema::valid(
                    definition,
                    engine.pack.catalog(),
                    &trigger.captured,
                ),
                "registered native payload: {trigger:?}; {definition:#?}"
            );
        }
        let player = projected_view(&engine, PlayerId(1));
        let graph = player.recipient().graph();
        assert_eq!(
            graph
                .pending_trigger_order
                .as_ref()
                .expect("public order")
                .queued
                .len(),
            2
        );
        assert!(
            projected_view(&engine, PlayerId(2))
                .recipient()
                .graph()
                .pending_trigger_order
                .is_none()
        );
        // Semantic search allocates its own recipient handles. Seed both
        // positions from that domain when comparing the answer's successor.
        let graph = engine.semantic_reference_graph(PlayerId(1)).unwrap();
        let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([233; 16]),
            [234; 32],
            engine.card_pack().clone(),
            &graph,
            &truth(&engine, &graph),
        )
        .expect("independent ordering root");
        let original =
            super::HypotheticalPosition::new(engine, 231, std::collections::BTreeMap::new())
                .into_semantic_position()
                .unwrap();
        let rebuilt = super::HypotheticalPosition::new(root, 232, bindings)
            .into_semantic_position()
            .unwrap();
        let answers = original.pending_answers(64).unwrap();
        assert_eq!(rebuilt.pending_answers(64).unwrap(), answers);
        let answer = answers.choices.first().expect("order");
        let actual = original.fork_after_answer(answer, 100_000).unwrap();
        let hypothetical = rebuilt.fork_after_answer(answer, 100_000).unwrap();
        let (
            crate::SemanticTransition::Complete {
                position: actual, ..
            },
            crate::SemanticTransition::Complete {
                position: hypothetical,
                ..
            },
        ) = (actual, hypothetical)
        else {
            panic!("ordering completion")
        };
        // These root bindings belong to the ordering recipient's domain.
        assert_eq!(
            hypothetical.references(PlayerId(1)).unwrap(),
            actual.references(PlayerId(1)).unwrap()
        );
    }
}

#[test]
fn face_down_exile_schedule_rebuilds_both_recipient_roots() {
    round_trip(Scene::FaceDown);
}

#[test]
fn scheduled_public_captures_hide_library_twins_and_reject_forged_scalars() {
    for scene in [Scene::Choice, Scene::SpellCast, Scene::FaceDown] {
        let first = produced(scene, false);
        let twin = produced(scene, true);
        for viewer in [PlayerId(1), PlayerId(2)] {
            let player = projected_view(&first, viewer);
            let graph = player.recipient().graph();
            assert_eq!(
                *graph,
                *projected_view(&twin, viewer).recipient().graph(),
                "{scene:?}: private twin"
            );
            let mut forged = graph.clone();
            let effect = forged
                .effects
                .iter_mut()
                .find(|effect| matches!(effect.kind, crate::state::EffectKind::DelayedTrigger(_)))
                .unwrap();
            let invalid_scalar = crate::state::TypedValue::Integer(i64::MAX.into());
            if matches!(scene, Scene::Choice) {
                effect.captured[0] = invalid_scalar;
            } else {
                effect.captured.push(invalid_scalar);
            }
            assert!(
                MagicEngine::from_semantic_graph_with_bindings(
                    MatchId([233; 16]),
                    [234; 32],
                    first.card_pack().clone(),
                    &forged,
                    &truth(&first, graph)
                )
                .is_err(),
                "{scene:?}: forged scalar"
            );
        }
    }
}

#[test]
fn waiting_turn_tags_reject_a_mismatched_scheduling_producer() {
    let engine = produced(Scene::Choice, false);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let player = projected_view(&engine, viewer);
        let graph = player.recipient().graph();
        for tag in [603_040, 603_060] {
            let mut forged = graph.clone();
            let effect = forged
                .effects
                .iter_mut()
                .find(|effect| matches!(effect.kind, crate::state::EffectKind::DelayedTrigger(_)))
                .expect("delayed effect");
            let crate::state::EffectKind::DelayedTrigger(delayed) = &mut effect.kind else {
                panic!("delayed effect");
            };
            delayed.event_kind = crate::state::RuleTag(tag);
            assert!(
                MagicEngine::from_semantic_graph_with_bindings(
                    MatchId([233; 16]),
                    [234; 32],
                    engine.card_pack().clone(),
                    &forged,
                    &truth(&engine, graph),
                )
                .is_err()
            );
        }
    }
}

fn advance_observably(engine: &mut MagicEngine, driver: &mut Driver) {
    for _ in 0..64 {
        for viewer in [PlayerId(1), PlayerId(2)] {
            projected_view(engine, viewer);
        }
        if engine.active_player() == Some(PlayerId(2)) {
            return;
        }
        match engine.active_flow().priority {
            crate::state::PriorityState::Window { .. } => {
                driver.pass_holder(engine);
            }
            crate::state::PriorityState::Unavailable => match engine.active_flow().turn.step {
                Some(crate::state::StepKind::DeclareAttackers) => driver.commit(
                    engine,
                    PlayerId(1),
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: Vec::new(),
                        defender: PlayerId(2),
                        bands: Vec::new(),
                    },
                ),
                Some(crate::state::StepKind::DeclareBlockers) => driver.commit(
                    engine,
                    PlayerId(2),
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                ),
                step => panic!("unexpected unavailable priority at {step:?}"),
            },
            crate::state::PriorityState::TriggerPlacement { .. } => {
                panic!("unexpected future trigger placement")
            }
        }
    }
    panic!("bounded schedule completion");
}

#[test]
fn reconstructed_schedules_fire_through_public_trigger_payloads() {
    for scene in [Scene::Choice, Scene::SpellCast, Scene::FaceDown] {
        let engine = produced(scene, false);
        for viewer in [PlayerId(1), PlayerId(2)] {
            let player = projected_view(&engine, viewer);
            let graph = player.recipient().graph();
            let (mut root, _) = MagicEngine::from_semantic_graph_with_bindings(
                MatchId([233; 16]),
                [234; 32],
                engine.card_pack().clone(),
                graph,
                &truth(&engine, graph),
            )
            .unwrap();
            let mut native = engine.clone();
            for state in [&mut native, &mut root] {
                let mut driver = Driver::new();
                driver.next_command = 1000;
                driver.checkpoint(state);
                if matches!(scene, Scene::SpellCast) {
                    let spell =
                        state.objects_in(state.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
                    driver.commit(
                        state,
                        PlayerId(1),
                        MagicCommand::CastSpell { object: spell },
                    );
                }
                advance_observably(state, &mut driver);
                if matches!(scene, Scene::FaceDown) {
                    assert!(
                        state
                            .objects_in(state.location(ZoneKind::Exile, None))
                            .is_empty()
                    );
                }
                if matches!(scene, Scene::Choice | Scene::FaceDown) {
                    assert_eq!(
                        state
                            .objects_in(state.location(ZoneKind::Hand, Some(PlayerId(1))))
                            .len(),
                        2
                    );
                }
                if matches!(scene, Scene::SpellCast) {
                    let source = state
                        .objects_in(state.location(ZoneKind::Battlefield, None))
                        .iter()
                        .copied()
                        .find(|object| {
                            state.card_definition(*object)
                                == state.pack.id_for_name("Mountain Titan")
                        })
                        .unwrap();
                    assert_eq!(
                        crate::game::source_counter::target_count(
                            state.rules_query(),
                            &crate::state::TargetRef::Object(source),
                            vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag(),
                        ),
                        Some(1),
                        "the spell watcher never fires again at the end step"
                    );
                }
            }
            for recipient in [PlayerId(1), PlayerId(2)] {
                assert_eq!(
                    root.semantic_reference_graph(recipient).unwrap(),
                    native.semantic_reference_graph(recipient).unwrap(),
                    "{scene:?}: native and independent root after delayed firing"
                );
            }
        }
    }
}

#[test]
fn face_down_move_binding_drops_the_departed_exile_occurrence() {
    let mut native = produced(Scene::FaceDown, false);
    let player = projected_view(&native, PlayerId(1));
    let graph = player.recipient().graph();
    let mut root = MagicEngine::from_semantic_graph(
        MatchId([233; 16]),
        [234; 32],
        native.card_pack().clone(),
        graph,
        &truth(&native, graph),
    )
    .unwrap();
    for engine in [&mut native, &mut root] {
        let old = engine.objects_in(engine.location(ZoneKind::Exile, None))[0];
        crate::game::test_support::move_to_zone(
            engine,
            old,
            ZoneKind::Exile,
            None,
            crate::state::ObjectRole::ZoneCard,
            900,
        );
        let current = engine.objects_in(engine.location(ZoneKind::Exile, None))[0];
        assert_ne!(current, old);
        let player = projected_view(engine, PlayerId(1));
        let graph = player.recipient().graph();
        let delayed = graph
            .effects
            .iter()
            .find(|effect| {
                let crate::state::EffectKind::DelayedTrigger(delayed) = &effect.kind else {
                    return false;
                };
                vizier_content_magic::scheduled_face_down_return(
                    engine.pack.catalog(),
                    effect.program,
                    delayed.ability,
                )
            })
            .expect("face-down exile return");
        assert!(delayed.captured.is_empty());
        let mut driver = Driver::new();
        driver.next_command = 901;
        driver.checkpoint(engine);
        advance_observably(engine, &mut driver);
        assert_eq!(
            engine.objects_in(engine.location(ZoneKind::Exile, None)),
            &[current]
        );
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
                .len(),
            1
        );
    }
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            *projected_view(&native, viewer).recipient().graph(),
            *projected_view(&root, viewer).recipient().graph()
        );
    }
}
