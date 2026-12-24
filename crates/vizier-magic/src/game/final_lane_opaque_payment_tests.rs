//! Real Mask positions must not make an unrelated ordinary payment uncertain.
use super::*;
use crate::recipient::knowledge_batch::RecipientKnowledge;
use crate::{
    RecipientPaymentFacts, RecipientPaymentRoot, SemanticHiddenRights, SemanticReferenceGraph,
    SemanticRootHypothesis, SimulationError,
};
use std::collections::BTreeMap;

struct FactsOnly;
impl crate::RecipientHypothesisSource for FactsOnly {
    fn sample_root(
        &self,
        _: &CardPack,
        _: &SemanticReferenceGraph,
        _: &RecipientKnowledge,
        _: &BTreeMap<PlayerId, SemanticHiddenRights>,
        _: [u8; 32],
    ) -> Result<SemanticRootHypothesis, SimulationError> {
        panic!("payment must not sample an opaque physical card")
    }
    fn payment_root(
        &self,
        pack: &CardPack,
        graph: &SemanticReferenceGraph,
        knowledge: &RecipientKnowledge,
        rights: &BTreeMap<PlayerId, SemanticHiddenRights>,
        _: [u8; 32],
    ) -> Result<RecipientPaymentRoot, SimulationError> {
        RecipientPaymentFacts::from_view(pack, graph, knowledge, rights)
            .map(RecipientPaymentRoot::Facts)
    }
}

fn fixture(card: &str) -> MagicEngine {
    let (mut engine, _, mut driver, _) = resolve_masked_card(MatchId(*b"mask-cost-000001"), card);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))[0];
    let game = engine.state.root_game;
    for player in engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .values_mut()
    {
        player.unlimited_mana = false;
    }
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(2))
        .unwrap()
        .mana = vec![ManaUnit {
        kind: ManaKind::Green,
        amount: 2_i64.into(),
        source: ObjectReference::Live(source),
        produced_by: EventSeq(0),
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: ManaExpiry::Step,
    }];
    engine
}

fn root(engine: &MagicEngine, view: &crate::PlayerView) -> MagicEngine {
    let recipient = view.recipient();
    let facts = RecipientPaymentFacts::from_view(
        engine.card_pack(),
        recipient.graph(),
        recipient.knowledge(),
        recipient.rights(),
    )
    .unwrap();
    MagicEngine::from_payment_facts_with_bindings(
        MatchId(*b"mask-cost-root01"),
        [97; 32],
        engine.card_pack().clone(),
        recipient.graph(),
        &facts,
    )
    .expect("opaque cost root")
    .0
}

#[test]
fn opaque_current_cost_root_has_public_values_without_a_physical_definition() {
    let engine = fixture(PHANTOM_MONSTER);
    let view = opponent_masked_player_view(&engine);
    let root = root(&engine, &view);
    let opaque = root
        .objects_in(root.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| root.card_definition(*object).is_none())
        .expect("opaque native object");
    let card = root
        .rules_query()
        .object(opaque)
        .unwrap()
        .representation
        .card_like()
        .unwrap();
    assert!(matches!(
        card.substrate,
        crate::state::CardSubstrate::Opaque { owner: PlayerId(1) }
    ));
    assert!(card.components().is_empty());
    assert_eq!(
        crate::game::evaluator::RuntimeQueries::object_is_token(
            &root.rules_query(),
            &ObjectReference::Live(opaque)
        ),
        Some(false)
    );
    assert_eq!(root.deck_presentation_origin(opaque), None);
    let placeholder_name = root.current_characteristics(opaque).unwrap().name;
    assert_eq!(
        crate::game::evaluator::RuntimeQueries::object_has_card_name(
            &root.rules_query(),
            &ObjectReference::Live(opaque),
            placeholder_name
        ),
        Some(false)
    );
    assert_eq!(
        crate::game::evaluator::RuntimeQueries::object_has_original_expansion(
            &root.rules_query(),
            &ObjectReference::Live(opaque),
            "ARN".parse().unwrap()
        ),
        Some(false)
    );
    let durable = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|id| {
            engine
                .rules_query()
                .object(*id)
                .unwrap()
                .representation
                .card_like()
                .is_some_and(|card| card.face.face_down.is_some())
        })
        .unwrap();
    assert_eq!(
        engine
            .rules_query()
            .object_reference_mana_value(&ObjectReference::Live(durable)),
        Some(0_i64.into())
    );
    assert_eq!(root.owner(opaque), Some(PlayerId(1)));
    assert_eq!(
        root.current_characteristics(opaque).unwrap().power,
        Some(2_i64.into())
    );
    assert_eq!(
        root.rules_query()
            .object_reference_mana_value(&ObjectReference::Live(opaque)),
        Some(0_i64.into())
    );
    assert_eq!(
        root.rules_query()
            .object_reference_mana_cost(&ObjectReference::Live(opaque)),
        None
    );
    assert_eq!(
        root.project(PlayerId(2)).battlefield[0].definition,
        crate::VisiblePermanentDefinition::FaceDown
    );
}

#[test]
fn opaque_current_does_not_change_an_unrelated_private_payment() {
    let mut previous_view = None;
    let mut previous_payment = None;
    for card in [PHANTOM_MONSTER, PHANTASMAL_FORCES] {
        let engine = fixture(card);
        let before = engine.state().canonical_hash();
        let view = opponent_masked_player_view(&engine);
        if let Some(previous) = &previous_view {
            assert_eq!(previous, &view);
        }
        previous_view = Some(view.clone());
        let request = view
            .recipient()
            .search_request(&FactsOnly, &[], 1, [97; 32]);
        let prepared = crate::prepare_recipient_interactions(
            engine.card_pack(),
            &request,
            view.view(),
            crate::PaymentPlanningLimits {
                outcome_scope: crate::PaymentOutcomeScope::CostBoundary,
                ..Default::default()
            },
        )
        .expect("ordinary private preparation beside opaque Mask card");
        let payment = prepared
            .payments
            .iter()
            .find(|offer| offer.action.is_some())
            .expect("Bear offer");
        let report = payment.report.as_ref().expect("ordinary known cost");
        let plan = report.plan.as_ref().expect("payable Bear");
        assert!(payment.comparison_key.is_some());
        let result = (
            payment.action.clone(),
            plan.decision.clone(),
            payment.comparison_key,
            report.candidates,
        );
        if let Some(previous) = &previous_payment {
            assert_eq!(previous, &result);
        }
        previous_payment = Some(result);
        assert_eq!(engine.state().canonical_hash(), before);
    }
}

#[test]
fn opaque_cost_objects_cannot_be_serialized_as_durable_cards() {
    let engine = fixture(PHANTOM_MONSTER);
    let view = opponent_masked_player_view(&engine);
    let root = root(&engine, &view);
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| root.serialization_record()))
            .is_err()
    );
    let mut record = engine.serialization_record();
    record.state = root.state().clone();
    record.initial_state = record.state.clone();
    assert!(matches!(
        MagicEngine::from_serialization_record(engine.card_pack().clone(), record),
        Err(crate::EngineRestoreError::InvalidDomain(_))
    ));
}

#[test]
fn opaque_identity_is_required_by_complete_rules_roots_but_not_cost_facts() {
    let engine = fixture(PHANTOM_MONSTER);
    let view = opponent_masked_player_view(&engine);
    let recipient = view.recipient();
    let facts = RecipientPaymentFacts::from_view(
        engine.card_pack(),
        recipient.graph(),
        recipient.knowledge(),
        recipient.rights(),
    )
    .unwrap();
    assert_eq!(
        facts.complete_hypothesis(recipient.graph()),
        Err(SimulationError::OpaqueCardIdentity)
    );
    // The same permitted input admits the bounded cost owner without any
    // hypothesis, physical card, or opaque printing assignment.
    let _ = root(&engine, &view);
}

fn retained_fixture() -> MagicEngine {
    const FOG: &str = "27e9db49-7af7-4bef-ad4c-bf5dfb92030d";
    let (mut engine, _, mut driver, permanent) =
        resolve_masked_card_with_opponent(MatchId(*b"mask-cost-past01"), PHANTOM_MONSTER, &[FOG]);
    let game = engine.state.root_game;
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = true;
    let twiddle = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, TWIDDLE);
    driver.cast_target(&mut engine, PlayerId(1), twiddle, Target::Object(permanent));
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            permanent,
            game,
            engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1003),
            actor: ActorId(101),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)));
    driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))[0];
    for player in engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .values_mut()
    {
        player.unlimited_mana = false;
    }
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(2))
        .unwrap()
        .mana = vec![ManaUnit {
        kind: ManaKind::Green,
        amount: 1_i64.into(),
        source: ObjectReference::Live(source),
        produced_by: EventSeq(0),
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: ManaExpiry::Step,
    }];
    engine
}

#[test]
fn opaque_retained_target_keeps_no_physical_successor_and_allows_unrelated_payment() {
    use crate::game::evaluator::{RuntimeLookup, RuntimeQueries};
    let engine = retained_fixture();
    let view = opponent_masked_player_view(&engine);
    assert!(
        view.recipient()
            .graph()
            .snapshots
            .iter()
            .any(|row| matches!(
                row.representation,
                crate::SemanticRowRepresentation::OpaqueFaceDown(_)
            ))
    );
    let root = root(&engine, &view);
    let known = root
        .state
        .last_known
        .values()
        .iter()
        .find(|known| {
            known.object.representation.card_like().is_some_and(|card| {
                matches!(card.substrate, crate::state::CardSubstrate::Opaque { .. })
            })
        })
        .expect("opaque retained occurrence");
    assert_eq!(
        RuntimeQueries::current_object(&root.rules_query(), &ObjectReference::LastKnown(known.id)),
        RuntimeLookup::Unavailable
    );
    assert_eq!(known.characteristics.power, Some(2_i64.into()));
    let request = view
        .recipient()
        .search_request(&FactsOnly, &[], 1, [97; 32]);
    let prepared = crate::prepare_recipient_interactions(
        engine.card_pack(),
        &request,
        view.view(),
        crate::PaymentPlanningLimits {
            outcome_scope: crate::PaymentOutcomeScope::CostBoundary,
            ..Default::default()
        },
    )
    .expect("private cost preparation beside opaque retained target");
    assert!(
        prepared.payments.iter().any(|offer| offer
            .report
            .as_ref()
            .is_ok_and(|report| report.plan.is_some())),
        "known Fog cost is payable"
    );
}

#[test]
fn opaque_cost_domain_refuses_reveal_move_and_retirement() {
    let engine = fixture(PHANTOM_MONSTER);
    let view = opponent_masked_player_view(&engine);
    let root = root(&engine, &view);
    let opaque = root
        .objects_in(root.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| root.card_definition(*object).is_none())
        .unwrap();
    let before = root
        .rules_query()
        .object(opaque)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .face
        .clone();
    let mut after = before.clone();
    after.face_down = None;
    let movement = root
        .zone_batch(&[ZoneChangeRequest::move_to(
            opaque,
            root.state.active_game_id(),
            root.location(ZoneKind::Graveyard, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let retirement = root
        .zone_batch(&[ZoneChangeRequest::retire(opaque)])
        .unwrap();
    for mutation in [
        MagicEventKind::FaceStateChanged {
            object: opaque,
            before,
            after,
        },
        MagicEventKind::ZoneChanged(movement),
        MagicEventKind::ZoneChanged(retirement),
    ] {
        let mut changed = root.clone();
        let mut events = Vec::new();
        let mut transaction = crate::state::EventTransaction::new_production(&mut changed.state, 4);
        crate::game::opening_hands::stage(&mut transaction, &mut events, mutation, RuleTag(998))
            .unwrap();
        transaction.commit().unwrap();
        assert_eq!(
            changed.validate_cost_query_regions(),
            Err(SimulationError::IncompleteKnowledge)
        );
    }
    assert!(root.validate_cost_query_regions().is_ok());
}

#[test]
fn mask_payment_checks_each_printed_type_before_turning_the_spell_face_down() {
    use vizier_content_magic::ManaSpendRestrictionDefinition as Restriction;
    let pack = supported_playtest_pack();
    let artifact = pack
        .catalog()
        .registries
        .card_types
        .id_for("Artifact")
        .unwrap();
    let restrictions = Restriction::cast_card_type_or_non_spell_costs(artifact)
        .map(|definition| crate::state::ManaRestrictionId::from_definition(definition).unwrap());
    let rule = crate::game::face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS;
    let mut profile = crate::SemanticOpaqueFaceDown {
        rule,
        cast_method: Some(rule),
        mask_payment: Some(vec![crate::state::FaceDownCastMana {
            kind: ManaKind::Colorless,
            amount: 3_i64.into(),
            restrictions: restrictions.to_vec(),
            snow: false,
        }]),
    };
    let alloy = pack
        .id_for_oracle("efb0394c-2a45-4dd8-bca3-08704056fa31")
        .unwrap();
    let farfinder = pack
        .id_for_oracle("7d306de8-a93b-429b-9436-0501be97dc8d")
        .unwrap();
    assert!(profile.permits_card(&pack, alloy));
    assert!(!profile.permits_card(&pack, farfinder));
    profile.mask_payment.as_mut().unwrap()[0]
        .restrictions
        .clear();
    assert!(profile.permits_card(&pack, farfinder));
}
