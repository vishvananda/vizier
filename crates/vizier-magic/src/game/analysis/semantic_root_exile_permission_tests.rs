//! Public exile permissions retain exact incarnations and paid mana, not decks.
use std::sync::OnceLock;

use super::{projected_view, truth};
use crate::game::analysis::simulation_actions::Context;
use crate::game::test_support::Driver;
use crate::state::{ObjectReference, ZoneKind};
use crate::{CardPack, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

fn produced(cauldron: bool, twin: bool) -> MagicEngine {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            let source = std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/player-view-exile-permission.jsonl"
            ))
            .expect("exile permission source");
            CardPack::from_json_lines(&source).expect("typed permission pack")
        })
        .clone();
    let hidden = if twin { "Mountain" } else { "Forest" };
    let (source, land, count) = if cauldron {
        ("Ice Cauldron", "Island", 2)
    } else {
        ("Elkin Bottle", "Forest", 6)
    };
    let mut rows = vec![(source, PlayerId(1), ZoneKind::Battlefield)];
    if !cauldron {
        rows.push((source, PlayerId(1), ZoneKind::Battlefield));
    }
    rows.extend(std::iter::repeat_n(
        (land, PlayerId(1), ZoneKind::Battlefield),
        count,
    ));
    for player in [PlayerId(1), PlayerId(2)] {
        rows.extend(std::iter::repeat_n((hidden, player, ZoneKind::Library), 6));
    }
    rows.push((hidden, PlayerId(2), ZoneKind::Hand));
    if cauldron {
        rows.push(("Exile Blue Spell", PlayerId(1), ZoneKind::Hand));
    } else {
        rows.extend(std::iter::repeat_n(
            ("Exile Free Spell", PlayerId(1), ZoneKind::Library),
            2,
        ));
    }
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
        MagicEngine::new_puzzle(MatchId([251; 16]), [252; 32], pack, &setup).expect("scene");
    let mut driver = Driver::new();
    for ability in engine.available_mana_abilities(PlayerId(1)) {
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateManaAbility {
                activation: ability,
            },
        );
    }
    let sources = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| engine.card_definition(*object) == engine.pack.id_for_name(source))
        .collect::<Vec<_>>();
    for source in sources {
        let command = MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        };
        if cauldron {
            let MagicOutcome::SuspendedVariables(choice) =
                driver.submit(&mut engine, PlayerId(1), command, String::new())
            else {
                panic!("activation X choice");
            };
            driver.commit(
                &mut engine,
                PlayerId(1),
                choice
                    .choose(crate::state::VariableId(0), 2.into())
                    .unwrap(),
            );
            let mut completed = false;
            for _ in 0..4 {
                if let MagicOutcome::SuspendedObjectChoice(choice) = driver.pass_holder(&mut engine)
                {
                    assert_eq!(choice.candidates.len(), 1);
                    driver.commit(
                        &mut engine,
                        PlayerId(1),
                        choice.choose(choice.candidates[0]).unwrap(),
                    );
                    completed = true;
                    break;
                }
            }
            assert!(completed, "linked exile choice");
        } else {
            driver.commit(&mut engine, PlayerId(1), command);
            driver.resolve(&mut engine);
        }
    }
    engine
}

#[test]
fn public_exile_permissions_rebuild_exact_incarnations_and_paid_mana() {
    for cauldron in [false, true] {
        let engine = produced(cauldron, false);
        for viewer in [PlayerId(1), PlayerId(2)] {
            let player = projected_view(&engine, viewer);
            let graph = player.recipient().graph();
            assert_eq!(graph.effects.len(), 2);
            let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
                MatchId([253; 16]),
                [254; 32],
                engine.card_pack().clone(),
                graph,
                &truth(&engine, graph),
            )
            .expect("independent permission root");
            let checkpoint = MagicEngine::from_serialization_record(
                root.card_pack().clone(),
                root.serialization_record(),
            )
            .expect("permission checkpoint");
            assert_eq!(
                checkpoint.serialization_record(),
                root.serialization_record()
            );
            let (context, _) = Context::semantic_seed(&root, &bindings, viewer).expect("context");
            assert_eq!(
                super::super::export(&root, &context).expect("reexport"),
                *graph
            );
            let exile = root.objects_in(root.location(ZoneKind::Exile, None));
            assert_eq!(exile.len(), if cauldron { 1 } else { 2 });
            for object in exile {
                assert!(crate::game::exile_play_permission::allows(
                    &root,
                    PlayerId(1),
                    *object
                ));
                assert!(!crate::game::exile_play_permission::allows(
                    &root,
                    PlayerId(2),
                    *object
                ));
            }
            if cauldron {
                let source = graph
                    .battlefield
                    .iter()
                    .find(|row| {
                        row.representation.card_definition()
                            == root.pack.id_for_name("Ice Cauldron")
                    })
                    .expect("cauldron");
                let (_, notes) = crate::game::linked_exile_mana::latest_notes(
                    root.rules_query(),
                    &ObjectReference::Live(bindings[&source.handle]),
                )
                .expect("paid mana note");
                assert_eq!(
                    notes,
                    [
                        (crate::state::ManaKind::Blue, 1),
                        (crate::state::ManaKind::Blue, 1)
                    ]
                );
            }
            let facts = crate::RecipientPaymentFacts::from_view(
                engine.card_pack(),
                graph,
                player.recipient().knowledge(),
                player.recipient().rights(),
            )
            .expect("facts without private decks");
            let (cost, _) = MagicEngine::from_payment_facts_with_bindings(
                MatchId([253; 16]),
                [254; 32],
                engine.card_pack().clone(),
                graph,
                &facts,
            )
            .expect("permission cost root without successor hypotheses");
            for object in cost.objects_in(cost.location(ZoneKind::Exile, None)) {
                assert!(crate::game::exile_play_permission::allows(
                    &cost,
                    PlayerId(1),
                    *object
                ));
            }
        }
    }
}

#[test]
fn public_exile_permission_roots_do_not_grant_later_exile_incarnations() {
    for cauldron in [false, true] {
        let engine = produced(cauldron, false);
        let player = projected_view(&engine, PlayerId(1));
        let graph = player.recipient().graph();
        let mut root = MagicEngine::from_semantic_graph(
            MatchId([253; 16]),
            [254; 32],
            engine.card_pack().clone(),
            graph,
            &truth(&engine, graph),
        )
        .expect("permission root");
        let object = root.objects_in(root.location(ZoneKind::Exile, None))[0];
        let before = root
            .objects_in(root.location(ZoneKind::Exile, None))
            .to_vec();
        crate::game::test_support::move_to_zone(
            &mut root,
            object,
            ZoneKind::Exile,
            None,
            crate::state::ObjectRole::ZoneCard,
            900,
        );
        let successor = root
            .objects_in(root.location(ZoneKind::Exile, None))
            .iter()
            .copied()
            .find(|object| !before.contains(object))
            .expect("new exile incarnation");
        assert!(!crate::game::exile_play_permission::allows(
            &root,
            PlayerId(1),
            successor
        ));
        let projected = projected_view(&root, PlayerId(1));
        assert_eq!(projected.recipient().graph().effects.len(), 1);
        if cauldron {
            let effect = &projected.recipient().graph().effects[0];
            let [
                crate::state::TypedValue::Bool(true),
                crate::state::TypedValue::Object(crate::SemanticObjectReference::Snapshot(card)),
                mana @ ..,
            ] = effect.captured.as_slice()
            else {
                panic!("the payment note retains the public exile snapshot");
            };
            assert_eq!(
                mana.len(),
                4,
                "the paid mana survives the expired card link"
            );
            assert!(
                projected
                    .recipient()
                    .graph()
                    .snapshots
                    .iter()
                    .any(|row| row.handle == *card)
            );
        }
    }
}

#[test]
fn public_exile_permission_graphs_hide_unrelated_hands_and_library_twins() {
    for cauldron in [false, true] {
        let engine = produced(cauldron, false);
        let twin = produced(cauldron, true);
        assert_eq!(
            projected_view(&engine, PlayerId(1)).recipient().graph(),
            projected_view(&twin, PlayerId(1)).recipient().graph(),
        );
        let mut hypothesis = truth(
            &engine,
            projected_view(&engine, PlayerId(1)).recipient().graph(),
        );
        let graph = projected_view(&engine, PlayerId(1));
        let forest = engine.pack.id_for_name("Forest").unwrap();
        let mountain = engine.pack.id_for_name("Mountain").unwrap();
        for cards in hypothesis
            .libraries
            .values_mut()
            .chain(hypothesis.hands.get_mut(&PlayerId(2)))
        {
            for definition in cards {
                if *definition == forest {
                    *definition = mountain;
                }
            }
        }
        MagicEngine::from_semantic_graph(
            MatchId([255; 16]),
            [255; 32],
            engine.card_pack().clone(),
            graph.recipient().graph(),
            &hypothesis,
        )
        .expect("unrelated hidden assignments do not bind permissions");
    }
}

#[test]
fn public_exile_permission_roots_reject_unexplained_payment_captures() {
    use crate::state::{EffectKind, PredicateId, TypedValue};
    let engine = produced(true, false);
    let player = projected_view(&engine, PlayerId(1));
    let graph = player.recipient().graph();
    let note = graph.effects.iter().position(|effect| matches!(&effect.kind,
        EffectKind::Query(query) if query.query == crate::game::linked_exile_mana::PAYMENT_NOTE
    )).expect("note");
    for mutation in 0..7 {
        let mut forged = graph.clone();
        let effect = &mut forged.effects[note];
        match mutation {
            0 => effect.captured[0] = TypedValue::Bool(false),
            1 => {
                effect.captured.pop();
            }
            2 => effect.captured[2] = TypedValue::Integer(7.into()),
            3 => effect.captured[3] = TypedValue::Integer((-1).into()),
            4 => effect.captured.push(TypedValue::Player(PlayerId(2))),
            5 | 6 => {
                let EffectKind::Query(query) = &mut effect.kind else {
                    unreachable!()
                };
                if mutation == 5 {
                    query.predicate = Some(PredicateId(1));
                } else {
                    query.priority = 1;
                }
            }
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([255; 16]),
                [255; 32],
                engine.card_pack().clone(),
                &forged,
                &truth(&engine, &forged),
            )
            .is_err(),
            "forged note {mutation}"
        );
    }
}
