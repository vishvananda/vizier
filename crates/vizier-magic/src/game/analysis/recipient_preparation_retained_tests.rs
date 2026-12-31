use super::*;
use crate::game::analysis::recipient_payment_prefix_tests::Fixture;
use crate::game::analysis::{semantic_references, simulation_actions::Context};
use crate::game::evaluator::{RuntimeLookup, RuntimeQueries};
use crate::recipient::knowledge_batch::RecipientKnowledge;
use crate::state::{
    AffectedSetPolicy, EffectKind, ManaKind, ManaRiderId, ObjectReference, ObjectRole, ZoneKind,
};
use crate::{
    RecipientPaymentFacts, SemanticCostSource, SemanticIncarnation, SemanticSnapshotHandle,
    SimulationError,
};

struct CostFactsOnly;

#[path = "recipient_preparation_block_history_tests.rs"]
mod block_history;

#[path = "recipient_preparation_incarnation_tests.rs"]
mod incarnations;

#[path = "recipient_preparation_resolving_tests.rs"]
mod resolving;

#[path = "recipient_preparation_tomb_tests.rs"]
mod tomb;

#[path = "recipient_preparation_effect_family_tests.rs"]
mod effect_families;

#[test]
fn private_cost_root_keeps_a_locked_growth_with_retained_mana() {
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/unlimited-playtest.vzc"
    )))
    .unwrap();
    let card = |name: &str, owner, zone| crate::PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card("Giant Growth", PlayerId(1), ZoneKind::Hand),
        card("Fog", PlayerId(1), ZoneKind::Hand),
        card("Grizzly Bears", PlayerId(1), ZoneKind::Battlefield),
        card("Black Lotus", PlayerId(1), ZoneKind::Battlefield),
    ];
    cards.extend((0..40).map(|_| card("Mountain", PlayerId(2), ZoneKind::Library)));
    let mut fixture = Fixture::with_cards(pack, cards);
    let game = fixture.engine.state.root_game;
    fixture
        .engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = true;
    let object = |name: &str, zone: ZoneKind| {
        fixture
            .engine
            .objects_in(
                fixture
                    .engine
                    .location(zone, (zone == ZoneKind::Hand).then_some(PlayerId(1))),
            )
            .iter()
            .copied()
            .find(|object| {
                fixture.engine.card_definition(*object) == fixture.engine.pack.id_for_name(name)
            })
            .unwrap()
    };
    let growth = object("Giant Growth", ZoneKind::Hand);
    let bear = object("Grizzly Bears", ZoneKind::Battlefield);
    let mut driver = crate::game::test_support::Driver::new();
    driver.cast_target(
        &mut fixture.engine,
        PlayerId(1),
        growth,
        crate::Target::Object(bear),
    );
    driver.resolve(&mut fixture.engine);
    fixture
        .engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = false;
    let lotus = fixture
        .engine
        .available_mana_abilities(PlayerId(1))
        .into_iter()
        .find(|ability| ability.mana_kind == Some(ManaKind::Green.into()))
        .unwrap();
    assert!(matches!(
        submit(
            &mut fixture.engine,
            PlayerId(1),
            12,
            MagicCommand::ActivateManaAbility { activation: lotus },
        ),
        MagicOutcome::Committed(_)
    ));
    let view = fixture.view();
    let graph = view.recipient().graph();
    let [effect] = graph.effects.as_slice() else {
        panic!("one locked growth effect")
    };
    assert!(matches!(
        (&effect.source, &effect.kind),
        (
            SemanticCostSource::Object(crate::SemanticObjectReference::Snapshot(_)),
            EffectKind::Continuous(continuous)
        ) if matches!(continuous.affected, AffectedSetPolicy::Locked(_))
    ));
    assert_eq!(
        graph
            .battlefield
            .iter()
            .find(|row| row.representation.card_definition()
                == fixture.engine.pack.id_for_name("Grizzly Bears"))
            .unwrap()
            .characteristics
            .power,
        Some(5.into())
    );
    let request = view
        .recipient()
        .search_request(&CostFactsOnly, &[], 1, [97; 32]);
    let prepared = prepare_recipient_interactions(
        fixture.engine.card_pack(),
        &request,
        view.view(),
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            ..PaymentPlanningLimits::default()
        },
    )
    .expect("private payment with locked growth");
    assert!(prepared.payments.iter().any(|offer| {
        offer
            .report
            .as_ref()
            .is_ok_and(|report| report.plan.is_some())
    }));
}

#[test]
fn private_cost_root_keeps_departed_source_mana_restrictions() {
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/sets/ARN-playtest.vzc"
    )))
    .expect("Arabian Nights pack");
    let card = |name: &str, zone| crate::PuzzleCard {
        definition: pack.id_for_name(name).expect("card"),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card("Metamorphosis", ZoneKind::Hand),
        card("Brass Man", ZoneKind::Battlefield),
        card("Brass Man", ZoneKind::Hand),
        card("Jandor's Saddlebags", ZoneKind::Hand),
    ];
    cards.extend((0..40).map(|_| crate::PuzzleCard {
        definition: pack.id_for_name("Mountain").unwrap(),
        owner: PlayerId(2),
        zone: ZoneKind::Library,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    }));
    let mut fixture = Fixture::with_cards(pack, cards);
    let game = fixture.engine.state.root_game;
    fixture
        .engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = true;
    let spell = fixture
        .engine
        .objects_in(fixture.engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .iter()
        .copied()
        .find(|object| {
            fixture.engine.card_definition(*object)
                == fixture.engine.pack.id_for_name("Metamorphosis")
        })
        .unwrap();
    let MagicOutcome::SuspendedPayment(payment) = submit(
        &mut fixture.engine,
        PlayerId(1),
        1,
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("Metamorphosis sacrifice")
    };
    let fodder = fixture
        .engine
        .objects_in(fixture.engine.location(ZoneKind::Battlefield, None))[0];
    assert!(matches!(
        submit(
            &mut fixture.engine,
            PlayerId(1),
            1,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: crate::ManaPaymentChoice::AutoPay {
                    sacrifices: vec![fodder],
                },
            },
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        submit(
            &mut fixture.engine,
            PlayerId(1),
            2,
            MagicCommand::PassPriority
        ),
        MagicOutcome::Committed(_)
    ));
    let outcome = submit(
        &mut fixture.engine,
        PlayerId(2),
        3,
        MagicCommand::PassPriority,
    );
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ),
        "{outcome:?}"
    );
    let color = fixture
        .engine
        .pending_value_decision()
        .expect("Metamorphosis resolution color choice");
    assert!(matches!(
        submit(
            &mut fixture.engine,
            PlayerId(1),
            3,
            MagicCommand::ChooseValue {
                decision_id: color.id,
                decision_revision: color.expected_revision,
                value: crate::state::DecisionValue::Color(crate::state::Color::Red),
            },
        ),
        MagicOutcome::Committed(_)
    ));
    fixture
        .engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = false;
    let view = fixture.view();
    let graph = view.recipient().graph();
    assert!(graph.players[0].mana.iter().any(|unit| {
        matches!(unit.source, crate::SemanticObjectReference::Snapshot(_))
            && !unit.restrictions.is_empty()
    }));
    let request = view
        .recipient()
        .search_request(&CostFactsOnly, &[], 1, [97; 32]);
    let prepared = prepare_recipient_interactions(
        fixture.engine.card_pack(),
        &request,
        view.view(),
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            ..PaymentPlanningLimits::default()
        },
    )
    .expect("private restricted-mana preparation");
    let payable = |name: &str| {
        let definition = fixture.engine.pack.id_for_name(name).unwrap();
        let handle = graph
            .recipient_hand
            .iter()
            .find(|row| row.definition == definition)
            .unwrap()
            .handle;
        prepared.payments.iter().any(|offer| {
            matches!(
                offer.action.as_ref().map(|action| &action.kind),
                Some(crate::SimulationActionKind::Cast(card)) if *card == handle
            ) && offer
                .report
                .as_ref()
                .is_ok_and(|report| report.plan.is_some())
        })
    };
    assert!(payable("Brass Man"), "restricted mana casts a creature");
    assert!(
        !payable("Jandor's Saddlebags"),
        "restricted mana cannot cast a noncreature"
    );
}

#[test]
fn private_cost_root_keeps_a_retained_mana_rider() {
    let mut fixture = fixture();
    let game = fixture.engine.state.root_game;
    fixture
        .engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .mana[0]
        .riders
        .push(ManaRiderId(1));
    let view = fixture.view();
    let recipient = view.recipient();
    let graph = recipient.graph();
    assert!(matches!(
        graph.players[0].mana[0].source,
        crate::SemanticObjectReference::Snapshot(_)
    ));
    let facts = RecipientPaymentFacts::from_view(
        fixture.engine.card_pack(),
        graph,
        recipient.knowledge(),
        recipient.rights(),
    )
    .unwrap();
    let (root, _) = MagicEngine::from_payment_facts_with_bindings(
        MatchId([97; 16]),
        [97; 32],
        fixture.engine.card_pack().clone(),
        graph,
        &facts,
    )
    .unwrap();
    assert_eq!(
        root.player(PlayerId(1)).unwrap().mana[0].riders,
        vec![ManaRiderId(1)]
    );
    let request = recipient.search_request(&CostFactsOnly, &[], 1, [97; 32]);
    let prepared = prepare_recipient_interactions(
        fixture.engine.card_pack(),
        &request,
        view.view(),
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            ..PaymentPlanningLimits::default()
        },
    )
    .expect("private rider-bearing preparation");
    assert!(prepared.payments.iter().any(|offer| {
        offer
            .report
            .as_ref()
            .is_ok_and(|report| report.plan.is_some())
    }));
}

#[path = "recipient_preparation_captured_rule_tests.rs"]
mod captured_rules;

impl crate::RecipientHypothesisSource for CostFactsOnly {
    fn sample_root(
        &self,
        _: &CardPack,
        _: &crate::SemanticReferenceGraph,
        _: &RecipientKnowledge,
        _: &std::collections::BTreeMap<PlayerId, crate::SemanticHiddenRights>,
        _: [u8; 32],
    ) -> Result<crate::SemanticRootHypothesis, SimulationError> {
        Err(SimulationError::UnsupportedProfile)
    }

    fn payment_root(
        &self,
        pack: &CardPack,
        graph: &crate::SemanticReferenceGraph,
        knowledge: &RecipientKnowledge,
        rights: &std::collections::BTreeMap<PlayerId, crate::SemanticHiddenRights>,
        _: [u8; 32],
    ) -> Result<crate::RecipientPaymentRoot, SimulationError> {
        RecipientPaymentFacts::from_view(pack, graph, knowledge, rights)
            .map(crate::RecipientPaymentRoot::Facts)
    }
}

fn fixture() -> Fixture {
    let mut fixture = Fixture::new(&["Grizzly Bears"], &["Black Lotus"]);
    let source = fixture
        .engine
        .available_mana_abilities(PlayerId(1))
        .into_iter()
        .find(|source| source.mana_kind == Some(ManaKind::Green.into()))
        .unwrap();
    assert!(matches!(
        submit(
            &mut fixture.engine,
            PlayerId(1),
            10,
            MagicCommand::ActivateManaAbility { activation: source }
        ),
        MagicOutcome::Committed(_)
    ));
    fixture
}

fn departed_ability_fixture(opponent: &str) -> Fixture {
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/unlimited-playtest.vzc"
    )))
    .unwrap();
    let card = |name: &str, owner, zone| crate::PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card("Lightning Bolt", PlayerId(1), ZoneKind::Hand),
        card("Fog", PlayerId(1), ZoneKind::Hand),
        card("Prodigal Sorcerer", PlayerId(1), ZoneKind::Battlefield),
        card("Mountain", PlayerId(1), ZoneKind::Battlefield),
        card("Forest", PlayerId(1), ZoneKind::Battlefield),
    ];
    cards.extend((0..40).map(|_| card(opponent, PlayerId(2), ZoneKind::Library)));
    let mut fixture = Fixture::with_cards(pack, cards);
    let object = |engine: &MagicEngine, name: &str, zone: ZoneKind| {
        let definition = engine.card_pack().id_for_name(name).unwrap();
        engine
            .objects_in(engine.location(zone, None))
            .iter()
            .copied()
            .find(|object| engine.card_definition(*object) == Some(definition))
            .unwrap()
    };
    let sorcerer = object(&fixture.engine, "Prodigal Sorcerer", ZoneKind::Battlefield);
    let result = submit(
        &mut fixture.engine,
        PlayerId(1),
        1,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: sorcerer,
                ability_ordinal: 0,
            },
        },
    );
    let MagicOutcome::Suspended(targets) = result else {
        panic!("Sorcerer target: {result:?}");
    };
    assert!(matches!(
        submit(
            &mut fixture.engine,
            PlayerId(1),
            1,
            targets
                .choose_single(crate::Target::Player(PlayerId(2)))
                .unwrap(),
        ),
        MagicOutcome::Committed(_)
    ));
    let mountain = fixture
        .engine
        .available_mana_abilities(PlayerId(1))
        .into_iter()
        .find(|source| source.source == object(&fixture.engine, "Mountain", ZoneKind::Battlefield))
        .unwrap();
    assert!(matches!(
        submit(
            &mut fixture.engine,
            PlayerId(1),
            2,
            MagicCommand::ActivateManaAbility {
                activation: mountain,
            },
        ),
        MagicOutcome::Committed(_)
    ));
    let bolt = fixture
        .engine
        .objects_in(fixture.engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .iter()
        .copied()
        .find(|card| {
            fixture.engine.card_definition(*card)
                == fixture.engine.card_pack().id_for_name("Lightning Bolt")
        })
        .unwrap();
    let result = submit(
        &mut fixture.engine,
        PlayerId(1),
        3,
        MagicCommand::CastSpell { object: bolt },
    );
    let MagicOutcome::Suspended(targets) = result else {
        panic!("Bolt target: {result:?}");
    };
    let result = submit(
        &mut fixture.engine,
        PlayerId(1),
        3,
        targets
            .choose_single(crate::Target::Object(sorcerer))
            .unwrap(),
    );
    let MagicOutcome::SuspendedPayment(payment) = result else {
        panic!("Bolt payment: {result:?}");
    };
    assert!(matches!(
        submit(
            &mut fixture.engine,
            PlayerId(1),
            3,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: crate::ManaPaymentChoice::auto_pay(),
            },
        ),
        MagicOutcome::Committed(_)
    ));
    for (player, id) in [(PlayerId(1), 4), (PlayerId(2), 5)] {
        assert!(matches!(
            submit(&mut fixture.engine, player, id, MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
    }
    fixture
}

#[test]
fn cost_root_keeps_departed_ability_source_unlinked() {
    let fixture = departed_ability_fixture("Forest");
    let view = fixture.view();
    let recipient = view.recipient();
    let graph = recipient.graph();
    assert_eq!(graph.stack.len(), 1);
    assert!(matches!(
        graph.stack[0].references.source,
        Some(crate::SemanticObjectReference::Snapshot(_))
    ));
    let facts = RecipientPaymentFacts::from_view(
        fixture.engine.card_pack(),
        graph,
        recipient.knowledge(),
        recipient.rights(),
    )
    .unwrap();
    let (root, bindings) = MagicEngine::from_payment_facts_with_bindings(
        MatchId([97; 16]),
        [97; 32],
        fixture.engine.card_pack().clone(),
        graph,
        &facts,
    )
    .unwrap();
    let (context, _) = Context::semantic_seed(&root, &bindings, graph.viewer).unwrap();
    let exported = semantic_references::export(&root, &context).unwrap();
    assert_eq!(exported.stack.len(), 1);
    assert_eq!(exported.stack[0].references, graph.stack[0].references);
    assert_eq!(exported.snapshots.len(), 1);
    assert_eq!(
        exported.snapshots[0].characteristics,
        graph.snapshots[0].characteristics
    );
    assert_eq!(exported.rules_history, graph.rules_history);
    let ability = root.objects_in(root.location(ZoneKind::Stack, None))[0];
    let ObjectRole::StackAbility(ability) = &root.rules_query().object(ability).unwrap().role
    else {
        panic!("retained ability");
    };
    let ObjectReference::LastKnown(id) = ability.source else {
        panic!("departed source");
    };
    let current = root
        .objects_in(root.location(ZoneKind::Graveyard, Some(PlayerId(1))))
        .iter()
        .copied()
        .find(|object| {
            root.card_definition(*object) == root.card_pack().id_for_name("Prodigal Sorcerer")
        })
        .unwrap();
    assert_ne!(
        root.rules_query().last_known(id).unwrap().object.id,
        current
    );
    assert_eq!(
        RuntimeQueries::current_object(&root.rules_query(), &ability.source),
        RuntimeLookup::Unavailable
    );
}

#[test]
fn private_payment_prepares_with_a_departed_ability_source_on_the_stack() {
    let mut expected_view = None;
    let mut expected_payment = None;
    for opponent in ["Forest", "Mountain"] {
        let fixture = departed_ability_fixture(opponent);
        let view = fixture.view();
        if let Some(expected) = &expected_view {
            assert_eq!(&view, expected);
        } else {
            expected_view = Some(view.clone());
        }
        let before = fixture.engine.state().canonical_hash();
        let request = view
            .recipient()
            .search_request(&CostFactsOnly, &[], 1, [97; 32]);
        let prepared = prepare_recipient_interactions(
            fixture.engine.card_pack(),
            &request,
            view.view(),
            PaymentPlanningLimits {
                outcome_scope: PaymentOutcomeScope::CostBoundary,
                ..PaymentPlanningLimits::default()
            },
        )
        .expect("private cost preparation");
        let payment = prepared
            .payments
            .iter()
            .find(|offer| offer.action.is_some())
            .expect("Fog offer");
        let report = payment.report.as_ref().expect("Fog payment plan");
        let plan = report.plan.as_ref().expect("whole payment");
        assert_eq!(plan.life_after, 20);
        assert!(plan.opportunities.is_none());
        let result = (
            payment.action.clone(),
            plan.decision.clone(),
            report.candidates,
        );
        if let Some(expected) = &expected_payment {
            assert_eq!(&result, expected);
        } else {
            expected_payment = Some(result);
        }
        assert_eq!(fixture.engine.state().canonical_hash(), before);
    }
}

#[test]
fn cost_root_keeps_a_retained_source_separate_from_a_same_face_current_card() {
    let fixture = fixture();
    let view = fixture.view();
    let recipient = view.recipient();
    let graph = recipient.graph();
    let facts = RecipientPaymentFacts::from_view(
        fixture.engine.card_pack(),
        graph,
        recipient.knowledge(),
        recipient.rights(),
    )
    .unwrap();
    let before = fixture.engine.serialization_record();
    let (root, bindings) = MagicEngine::from_payment_facts_with_bindings(
        MatchId([97; 16]),
        [97; 32],
        fixture.engine.card_pack().clone(),
        graph,
        &facts,
    )
    .unwrap();
    let unit = &root.player(PlayerId(1)).unwrap().mana[0];
    let ObjectReference::LastKnown(id) = unit.source else {
        panic!("retained mana source");
    };
    let known = root.rules_query().last_known(id).unwrap();
    let snapshot = graph
        .snapshots
        .iter()
        .find(|row| {
            row.representation.card_definition()
                == fixture.engine.card_pack().id_for_name("Black Lotus")
        })
        .unwrap();
    assert_eq!(*known.characteristics, snapshot.characteristics);
    assert_eq!(known.effective_owner, snapshot.owner);
    let current = graph
        .zones
        .iter()
        .flat_map(|zone| &zone.cards)
        .find(|row| {
            row.representation.card_definition() == snapshot.representation.card_definition()
        })
        .unwrap();
    let current = bindings[&current.handle];
    assert_ne!(known.object.id, current);
    assert_ne!(
        known.object.provenance.lineage,
        root.rules_query()
            .object(current)
            .unwrap()
            .provenance
            .lineage
    );
    assert_eq!(
        RuntimeQueries::current_object(&root.rules_query(), &unit.source),
        RuntimeLookup::Unavailable
    );
    let exported = root.semantic_reference_graph(PlayerId(1)).unwrap();
    assert_eq!(
        exported.recipient_outside_game,
        graph.recipient_outside_game
    );
    for (actual, expected) in exported.players.iter().zip(&graph.players) {
        assert_eq!(
            actual.outside_game, expected.outside_game,
            "retired construction witnesses are not available outside-game cards"
        );
    }
    assert_eq!(fixture.engine.serialization_record(), before);
}

#[test]
fn cost_root_declines_false_present_identity_and_unlinked_announcements() {
    let fixture = fixture();
    let view = fixture.view();
    let recipient = view.recipient();
    let graph = recipient.graph();
    let facts = RecipientPaymentFacts::from_view(
        fixture.engine.card_pack(),
        graph,
        recipient.knowledge(),
        recipient.rights(),
    )
    .unwrap();
    let mut present = graph.clone();
    present.snapshots[0].incarnation = SemanticIncarnation::Present(
        graph
            .zones
            .iter()
            .flat_map(|zone| &zone.cards)
            .next()
            .unwrap()
            .handle,
    );
    let mut linked_current_family = graph.clone();
    linked_current_family
        .zones
        .iter_mut()
        .flat_map(|zone| &mut zone.cards)
        .next()
        .unwrap()
        .references
        .source = Some(crate::SemanticObjectReference::Snapshot(
        graph.snapshots[0].handle,
    ));
    for graph in [&present, &linked_current_family] {
        assert!(matches!(
            MagicEngine::from_payment_facts_with_bindings(
                MatchId([97; 16]),
                [97; 32],
                fixture.engine.card_pack().clone(),
                graph,
                &facts
            ),
            Err(SimulationError::IncompleteKnowledge | SimulationError::InvalidObservation)
        ));
    }
}
