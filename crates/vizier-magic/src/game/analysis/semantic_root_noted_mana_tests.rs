//! Exact live and retained ability occurrences behind public stored mana notes.
use std::sync::OnceLock;

use super::{projected_view, truth, try_projected_view};
use crate::game::analysis::simulation_actions::Context;
use crate::game::test_support::Driver;
use crate::state::{ManaKind, ObjectReference, ObjectRole, RulesSource, ZoneKind};
use crate::{CardPack, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, ObjectId, PlayerId};

fn objects(engine: &MagicEngine, name: &str) -> Vec<ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| engine.card_definition(*object) == engine.pack.id_for_name(name))
        .collect()
}

fn produced(live: bool, twin: bool) -> MagicEngine {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            let source = std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/player-view-noted-mana.jsonl"
            ))
            .expect("noted mana fixture");
            CardPack::from_json_lines(&source).expect("typed noted mana pack")
        })
        .clone();
    let mut rows = vec![
        ("Jeweled Amulet", PlayerId(1), ZoneKind::Battlefield),
        ("Jeweled Amulet", PlayerId(1), ZoneKind::Battlefield),
        ("Noted Mana Untapper", PlayerId(1), ZoneKind::Battlefield),
        ("Noted Mana Untapper", PlayerId(1), ZoneKind::Battlefield),
        ("Mountain", PlayerId(1), ZoneKind::Battlefield),
        ("Forest", PlayerId(1), ZoneKind::Battlefield),
        ("Noted Mana Red Proof", PlayerId(1), ZoneKind::Hand),
        ("Noted Mana Green Proof", PlayerId(1), ZoneKind::Hand),
        ("Forest", PlayerId(2), ZoneKind::Hand),
    ];
    for player in [PlayerId(1), PlayerId(2)] {
        rows.extend(std::iter::repeat_n(
            (
                if twin { "Mountain" } else { "Forest" },
                player,
                ZoneKind::Library,
            ),
            4,
        ));
    }
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: rows
            .into_iter()
            .map(|(name, owner, zone)| PuzzleCard {
                definition: pack.id_for_name(name).unwrap(),
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect(),
    };
    let mut engine = MagicEngine::new_puzzle(MatchId([221; 16]), [222; 32], pack, &setup).unwrap();
    let amulets = objects(&engine, "Jeweled Amulet");
    let mut driver = Driver::new();
    for (amulet, land) in amulets.into_iter().zip(["Mountain", "Forest"]) {
        let activation = engine
            .available_mana_abilities(PlayerId(1))
            .into_iter()
            .find(|activation| {
                engine.card_definition(activation.source) == engine.pack.id_for_name(land)
            })
            .expect("land mana");
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateManaAbility { activation },
        );
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source: amulet,
                    ability_ordinal: 0,
                },
            },
        );
        if live {
            break;
        }
        driver.resolve(&mut engine);
    }
    engine
}

fn roots(engine: &MagicEngine, viewer: PlayerId) -> (MagicEngine, MagicEngine) {
    let player = projected_view(engine, viewer);
    let graph = player.recipient().graph();
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([223; 16]),
        [224; 32],
        engine.card_pack().clone(),
        graph,
        &truth(engine, graph),
    )
    .expect("independent noted mana root");
    let restored = MagicEngine::from_serialization_record(
        root.card_pack().clone(),
        root.serialization_record(),
    )
    .expect("complete noted mana checkpoint");
    assert_eq!(restored.serialization_record(), root.serialization_record());
    let (context, _) = Context::semantic_seed(&root, &bindings, viewer).unwrap();
    assert_eq!(super::super::export(&root, &context).unwrap(), *graph);
    let facts = crate::RecipientPaymentFacts::from_view(
        engine.card_pack(),
        graph,
        player.recipient().knowledge(),
        player.recipient().rights(),
    )
    .unwrap();
    let (cost, _) = MagicEngine::from_payment_facts_with_bindings(
        MatchId([223; 16]),
        [224; 32],
        engine.card_pack().clone(),
        graph,
        &facts,
    )
    .expect("noted mana cost root without private decks");
    (root, cost)
}

#[test]
fn noted_mana_binds_resolved_payment_in_both_roots() {
    for live in [true, false] {
        let engine = produced(live, false);
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = projected_view(&engine, viewer);
            assert_eq!(
                graph.recipient().graph().ability_snapshots.len(),
                if live { 0 } else { 2 }
            );
            let (root, cost) = roots(&engine, viewer);
            for candidate in [&engine, &root, &cost] {
                let notes = objects(candidate, "Jeweled Amulet")
                    .into_iter()
                    .map(|object| {
                        candidate
                            .rules_query()
                            .object(object)
                            .unwrap()
                            .stored_integer(0, (-1).into())
                            .get()
                    })
                    .collect::<Vec<_>>();
                assert_eq!(notes, if live { vec![-1, -1] } else { vec![3, 4] });
            }
        }
    }
}

#[test]
fn noted_mana_graphs_hide_library_twins_and_refuse_unbound_native_instances() {
    for live in [true, false] {
        let engine = produced(live, false);
        let twin = produced(live, true);
        for viewer in [PlayerId(1), PlayerId(2)] {
            assert_eq!(
                projected_view(&engine, viewer),
                projected_view(&twin, viewer)
            );
        }
        if live {
            continue;
        }
        for forged in [
            crate::state::AbilityInstanceId(0),
            crate::state::AbilityInstanceId(900),
            crate::state::AbilityInstanceId(u64::MAX),
            crate::game::activation::ability_instance(objects(&engine, "Mountain")[0]),
        ] {
            let mut changed = engine.clone();
            let amulet = objects(&changed, "Jeweled Amulet")[0];
            changed
                .state
                .objects_mut()
                .get_mut(amulet)
                .unwrap()
                .designations[0]
                .source = RulesSource::Ability(forged);
            for viewer in [PlayerId(1), PlayerId(2)] {
                assert!(try_projected_view(&changed, viewer).is_err());
            }
        }
        let mut changed = engine.clone();
        let amulet = objects(&changed, "Jeweled Amulet")[0];
        let RulesSource::Ability(instance) =
            changed.rules_query().object(amulet).unwrap().designations[0].source
        else {
            panic!("native noted occurrence");
        };
        let reference =
            crate::game::analysis::semantic_activation::instance_reference(&changed, instance)
                .unwrap();
        let corrupt = |object: &mut crate::state::ObjectState| {
            let ObjectRole::StackAbility(ability) = &mut object.role else {
                panic!("exact ability occurrence");
            };
            ability.instance = crate::state::AbilityInstanceId(u64::MAX);
        };
        match reference {
            ObjectReference::Live(object) => {
                corrupt(changed.state.objects_mut().get_mut(object).unwrap());
            }
            ObjectReference::LastKnown(id) => {
                std::sync::Arc::make_mut(&mut changed.state.last_known)
                    .edit(id, |row| corrupt(&mut row.object));
            }
        }
        for viewer in [PlayerId(1), PlayerId(2)] {
            assert!(try_projected_view(&changed, viewer).is_err());
        }
    }
}

fn spend_notes(engine: &mut MagicEngine) {
    let amulets = objects(engine, "Jeweled Amulet");
    let untappers = objects(engine, "Noted Mana Untapper");
    let mut driver = Driver::new();
    driver.next_command = 100;
    driver.checkpoint(engine);
    for (index, (amulet, untapper)) in amulets.into_iter().zip(untappers).enumerate() {
        let MagicOutcome::Suspended(choice) = driver.submit(
            engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source: untapper,
                    ability_ordinal: 0,
                },
            },
            String::new(),
        ) else {
            panic!("untap target");
        };
        driver.commit(
            engine,
            PlayerId(1),
            choice.choose_single(crate::Target::Object(amulet)).unwrap(),
        );
        driver.resolve(engine);
        let name = if index == 0 {
            "Noted Mana Red Proof"
        } else {
            "Noted Mana Green Proof"
        };
        let object = engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .iter()
            .copied()
            .find(|object| engine.card_definition(*object) == engine.pack.id_for_name(name))
            .unwrap();
        if index == 0 {
            driver.commit(
                engine,
                PlayerId(1),
                MagicCommand::ActivateManaAbility {
                    activation: crate::ManaAbilityActivation {
                        source: amulet,
                        ability_ordinal: 1,
                        mana_kind: None,
                        sacrifice: None,
                        counters_removed: None,
                    },
                },
            );
            assert_eq!(
                engine.player(PlayerId(1)).unwrap().mana[0].kind,
                ManaKind::Red
            );
            driver.commit(engine, PlayerId(1), MagicCommand::CastSpell { object });
        } else {
            let MagicOutcome::SuspendedPayment(payment) = driver.submit(
                engine,
                PlayerId(1),
                MagicCommand::CastSpell { object },
                String::new(),
            ) else {
                panic!("auto payment");
            };
            driver.commit(
                engine,
                PlayerId(1),
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: crate::ManaPaymentChoice::auto_pay(),
                },
            );
        }
        driver.resolve(engine);
        assert!(engine.player(PlayerId(1)).unwrap().mana.is_empty());
        assert_eq!(
            engine
                .rules_query()
                .object(amulet)
                .unwrap()
                .counters
                .get(&crate::CHARGE_COUNTER)
                .map_or(0, |count| count.get()),
            0
        );
        assert!(
            !engine
                .available_mana_abilities(PlayerId(1))
                .iter()
                .any(|activation| activation.source == amulet)
        );
    }
}

#[test]
fn reconstructed_noted_mana_is_spent_once_by_manual_and_auto_payment() {
    let engine = produced(false, false);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let (mut root, _) = roots(&engine, viewer);
        spend_notes(&mut root);
    }
    let mut native = engine;
    spend_notes(&mut native);
}

#[test]
fn noted_mana_roots_reject_missing_occurrence_bindings() {
    let engine = produced(false, false);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let player = projected_view(&engine, viewer);
        let graph = player.recipient().graph();
        let mut forged = graph.clone();
        forged.ability_snapshots.clear();
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([223; 16]),
                [224; 32],
                engine.card_pack().clone(),
                &forged,
                &truth(&engine, graph),
            )
            .is_err()
        );
        let facts = crate::RecipientPaymentFacts::from_view(
            engine.card_pack(),
            graph,
            player.recipient().knowledge(),
            player.recipient().rights(),
        )
        .unwrap();
        assert!(
            MagicEngine::from_payment_facts_with_bindings(
                MatchId([223; 16]),
                [224; 32],
                engine.card_pack().clone(),
                &forged,
                &facts,
            )
            .is_err()
        );
    }
}
