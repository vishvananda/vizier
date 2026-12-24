//! Paid public object selections retain their production group and incarnations.
use super::*;
use crate::game::analysis::simulation_actions::Context;
use crate::game::test_support::{Driver, recipient_truth};
use crate::state::{CostComponentKind, CostStage, ObjectRole, ZoneKind};
use crate::{
    AbilityActivation, CardPack, MagicCommand, MagicOutcome, ManaPaymentChoice,
    SemanticReferenceGraph, SemanticRootHypothesis, Target,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

#[derive(Clone, Copy, Debug)]
enum Scene {
    RuntimeSpell,
    RuntimeActivation,
    Buyback,
    Variable(usize),
}

fn pack() -> CardPack {
    static PACK: std::sync::OnceLock<CardPack> = std::sync::OnceLock::new();
    PACK.get_or_init(|| {
        CardPack::from_json_lines(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cards/player-view-public-costs.jsonl"
        )))
        .expect("generic public cost fixtures")
    })
    .clone()
}

fn object(engine: &MagicEngine, name: &str, zone: ZoneKind) -> ObjectId {
    let definition = engine.card_pack().id_for_name(name).expect("definition");
    *engine
        .objects_in(engine.location(zone, (zone != ZoneKind::Battlefield).then_some(PlayerId(1))))
        .iter()
        .find(|id| engine.card_definition(**id) == Some(definition))
        .expect("object")
}

fn paid(scene: Scene) -> MagicEngine {
    let pack = pack();
    let source = match scene {
        Scene::RuntimeSpell => "Recorded Black Spell",
        Scene::RuntimeActivation => "Recorded Black Ability",
        Scene::Buyback => "Recorded Buyback Spell",
        Scene::Variable(_) => "Recorded Variable Sacrifice",
    };
    let mut cards = [
        ("Recorded Swamp Tax", PlayerId(2), ZoneKind::Battlefield),
        ("Recorded Swamp", PlayerId(1), ZoneKind::Battlefield),
        ("Recorded Cost Creature", PlayerId(1), ZoneKind::Library),
        ("Recorded Cost Creature", PlayerId(2), ZoneKind::Library),
        (
            source,
            PlayerId(1),
            if matches!(scene, Scene::RuntimeSpell | Scene::Buyback) {
                ZoneKind::Hand
            } else {
                ZoneKind::Battlefield
            },
        ),
    ]
    .into_iter()
    .collect::<Vec<_>>();
    if matches!(scene, Scene::Buyback) {
        cards.retain(|(name, _, _)| *name != "Recorded Swamp Tax");
    }
    if let Scene::Variable(count) = scene {
        cards.extend(std::iter::repeat_n(
            ("Recorded Cost Creature", PlayerId(1), ZoneKind::Battlefield),
            count,
        ));
    }
    let setup = crate::PuzzleSetup {
        life: [20, 20],
        cards: cards
            .into_iter()
            .map(|(name, owner, zone)| crate::PuzzleCard {
                definition: pack.id_for_name(name).expect("setup definition"),
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect(),
    };
    let mut engine =
        MagicEngine::new_puzzle(MatchId([229; 16]), [230; 32], pack, &setup).expect("cost scene");
    let mut driver = Driver::new();
    let swamp = object(&engine, "Recorded Swamp", ZoneKind::Battlefield);
    let sacrifices = if matches!(scene, Scene::Variable(_)) {
        let creature = engine
            .card_pack()
            .id_for_name("Recorded Cost Creature")
            .unwrap();
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .filter(|id| engine.card_definition(*id) == Some(creature))
            .collect()
    } else {
        let activation = engine
            .available_mana_abilities(PlayerId(1))
            .into_iter()
            .find(|offer| offer.source == swamp)
            .expect("offered Swamp mana ability");
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateManaAbility { activation },
        );
        vec![swamp]
    };
    let command = if matches!(scene, Scene::RuntimeSpell | Scene::Buyback) {
        MagicCommand::CastSpell {
            object: object(&engine, source, ZoneKind::Hand),
        }
    } else {
        let source = object(&engine, source, ZoneKind::Battlefield);
        let definition = engine.card_definition(source).unwrap();
        let ordinal = engine
            .card_pack()
            .abilities(definition)
            .iter()
            .position(|ability| ability.activation.is_some())
            .expect("activation ordinal");
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: u32::try_from(ordinal).unwrap(),
            },
        }
    };
    let outcome = driver.submit(&mut engine, PlayerId(1), command, String::new());
    let outcome = if let MagicOutcome::Suspended(targets) = outcome {
        driver.submit(
            &mut engine,
            PlayerId(1),
            targets.choose_single(Target::Player(PlayerId(2))).unwrap(),
            String::new(),
        )
    } else {
        outcome
    };
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("cost {scene:?}: {outcome:?}")
    };
    let payment = if matches!(scene, Scene::Buyback) {
        let outcome = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::Buyback,
            },
            String::new(),
        );
        let MagicOutcome::SuspendedPayment(payment) = outcome else {
            panic!("buyback election: {outcome:?}")
        };
        payment
    } else {
        payment
    };
    super::super::fault_capture::arm();
    let paid = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay { sacrifices },
        },
        String::new(),
    );
    let notes = super::super::fault_capture::notes();
    super::super::fault_capture::disarm();
    assert!(
        matches!(paid, MagicOutcome::Committed(_)),
        "cost {scene:?}: {paid:?}, {notes:?}"
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .len(),
        1
    );
    if !matches!(scene, Scene::Variable(_)) {
        let stack = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
        let payment = match &engine.state.objects().get(stack).unwrap().role {
            ObjectRole::Spell(spell) => &spell.payment,
            ObjectRole::StackAbility(ability) => &ability.payment,
            role @ (ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. }) => panic!("paid stack role: {role:?}"),
        };
        assert_eq!(payment.payments.len(), 1);
        let entry = &payment.payments[0];
        assert_eq!(entry.kind, crate::state::ManaKind::Black);
        assert_eq!(entry.amount.get(), 1);
        let crate::state::RulesSource::Object(ObjectReference::LastKnown(snapshot)) = entry.source
        else {
            panic!("retain sacrificed mana source: {entry:?}");
        };
        assert_eq!(
            engine.rules_query().last_known(snapshot).unwrap().object.id,
            swamp
        );
    }
    Driver::new().checkpoint(&engine);
    engine
}

fn independent(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
) -> (MagicEngine, Context, u64) {
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([231; 16]),
        [232; 32],
        engine.card_pack().clone(),
        graph,
        hypothesis,
    )
    .expect("independent paid history");
    let (context, next) = Context::semantic_seed(&root, &bindings, graph.viewer).expect("context");
    assert_eq!(
        crate::game::analysis::semantic_references::export(&root, &context).unwrap(),
        *graph
    );
    (root, context, next)
}

fn parity(engine: &MagicEngine, count: usize) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let (native_context, mut native_next) =
            Context::semantic_seed(engine, &std::collections::BTreeMap::new(), viewer)
                .expect("native context");
        let graph = crate::game::analysis::semantic_references::export(engine, &native_context)
            .expect("paid graph");
        assert_eq!(graph.stack[0].references.ordered.len(), count);
        let (mut root, root_context, mut root_next) =
            independent(engine, &graph, &recipient_truth(engine, &graph));
        let mut native = engine.clone();
        for state in [&mut root, &mut native] {
            let mut driver = Driver::new();
            driver.next_command = 100;
            driver.resolve(state);
            assert!(state.pending_payment().is_none(), "do not repay history");
        }
        // Compare complete graphs in their continuing recipient namespaces.
        // Cold exports may allocate different fresh labels after a zone change.
        let root_context = root_context
            .refreshed(&root, &mut root_next)
            .expect("root refresh");
        let native_context = native_context
            .refreshed(&native, &mut native_next)
            .expect("native refresh");
        assert_eq!(
            comparable_result(&root, &root_context),
            comparable_result(&native, &native_context),
        );
    }
}

fn comparable_result(engine: &MagicEngine, context: &Context) -> SemanticReferenceGraph {
    let mut graph = crate::game::analysis::semantic_references::export(engine, context)
        .expect("resolved graph");
    for zone in &mut graph.zones {
        let configuration = &graph
            .locations
            .regions
            .iter()
            .find(|region| region.handle == zone.location.region)
            .expect("zone metadata")
            .configuration;
        // Exile has no rules order. Retain every row and handle, and keep
        // ordered regions exact rather than comparing physical arena order.
        if configuration.order == crate::state::RegionOrder::Unordered {
            zone.cards.sort_by_key(|card| card.handle);
        }
    }
    graph
}

fn without_tax(mut engine: MagicEngine) -> MagicEngine {
    let source = object(&engine, "Recorded Swamp Tax", ZoneKind::Battlefield);
    let batch = engine
        .zone_batch(&[crate::state::ZoneChangeRequest::move_to(
            source,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Graveyard, Some(PlayerId(2))),
            crate::state::RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .expect("tax departure");
    let mut driver = Driver::new();
    driver.next_command = 80;
    let meta = crate::MagicCommandMeta {
        origin: crate::CommandOrigin::System,
        ..driver.meta(&engine, PlayerId(2))
    };
    assert!(matches!(
        engine.commit(
            meta,
            crate::state::RulesSource::Rule(crate::state::RuleTag(997)),
            vec![crate::state::MagicEventKind::ZoneChanged(batch)],
        ),
        MagicOutcome::Committed(_)
    ));
    engine
}

#[test]
fn runtime_added_cost_history_rebuilds_both_recipients_without_repayment() {
    for scene in [Scene::RuntimeSpell, Scene::RuntimeActivation] {
        parity(&paid(scene), 1);
        parity(&without_tax(paid(scene)), 1);
    }
}

#[test]
fn buyback_object_cost_history_rebuilds_both_recipients_without_repayment() {
    let engine = paid(Scene::Buyback);
    let stack = engine.stack_objects()[0];
    let ObjectRole::Spell(spell) = &engine.state.objects().get(stack).unwrap().role else {
        panic!("buyback spell")
    };
    assert!(spell.choices.buyback_paid);
    assert_eq!(
        spell.cost.additional_object_cost_group_count(
            vizier_content_magic::ActivationSourceDisposition::None
        ),
        Some(1)
    );
    parity(&engine, 1);
}

#[test]
fn variable_sacrifice_history_retains_every_selected_incarnation() {
    for count in [1, 2] {
        parity(&paid(Scene::Variable(count)), count);
    }
}

#[test]
fn recorded_cost_visibility_rejects_private_occurrences_and_invalid_groups() {
    for scene in [Scene::RuntimeActivation, Scene::Variable(2)] {
        let engine = paid(scene);
        let stack = engine
            .state
            .objects()
            .iter()
            .find_map(|(_, object)| {
                let ObjectRole::StackAbility(ability) = &object.role else {
                    return None;
                };
                Some(ability.clone())
            })
            .unwrap();
        assert!(public_activation_selection(&engine, None, &stack));
        for mutation in 0..6 {
            let mut denied = stack.clone();
            match mutation {
                0 => denied.activation_cost = None,
                1 => denied
                    .activation_cost
                    .as_mut()
                    .unwrap()
                    .calculation_order
                    .clear(),
                2 => {
                    let cost = denied.activation_cost.as_mut().unwrap();
                    cost.calculation_order
                        .extend(std::iter::repeat_n(CostStage::Additional, 5));
                }
                3 => {
                    for component in &mut denied.activation_cost.as_mut().unwrap().components {
                        component.kind = CostComponentKind::NonMana(crate::state::RuleTag(999));
                    }
                }
                4 => denied
                    .activation_cost
                    .as_mut()
                    .unwrap()
                    .calculation_order
                    .push(CostStage::Additional),
                _ => {
                    denied.activation_cost.as_mut().unwrap().components.pop();
                }
            }
            assert!(
                !public_activation_selection(&engine, None, &denied),
                "{scene:?} {mutation}"
            );
        }
        let mut private = stack.clone();
        private.choices.ordered_objects[0] =
            ObjectReference::Live(object(&engine, "Recorded Cost Creature", ZoneKind::Library));
        assert!(!public_activation_selection(&engine, None, &private));
        let ObjectReference::LastKnown(snapshot) = stack.choices.ordered_objects[0] else {
            panic!("historical selection")
        };
        for scope in [
            VisibilityScope::Private,
            VisibilityScope::Players(vec![PlayerId(1)]),
        ] {
            let mut hidden = engine.clone();
            std::sync::Arc::make_mut(&mut hidden.state.last_known)
                .edit(snapshot, |row| row.visibility = scope);
            assert!(!public_activation_selection(&hidden, None, &stack));
            assert!(hidden.semantic_reference_graph(PlayerId(2)).is_err());
        }
        let mut duplicate = stack.clone();
        duplicate
            .choices
            .ordered_objects
            .push(duplicate.choices.ordered_objects[0].clone());
        assert!(!public_activation_selection(&engine, None, &duplicate));
    }
}

#[test]
fn recorded_cost_history_keeps_hidden_library_twins_indistinguishable() {
    for scene in [Scene::RuntimeSpell, Scene::Variable(2)] {
        let engine = paid(scene);
        let graph = engine
            .semantic_reference_graph(PlayerId(2))
            .expect("opponent graph");
        let mut hypothesis = recipient_truth(&engine, &graph);
        hypothesis
            .libraries
            .get_mut(&PlayerId(1))
            .unwrap()
            .fill(engine.card_pack().id_for_name("Recorded Swamp").unwrap());
        independent(&engine, &graph, &hypothesis);
    }
}
