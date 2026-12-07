use super::*;
use crate::state::{
    KnowledgeMask, MagicEventKind, ObjectRole, RegionPlacement, RuleTag, RulesSource,
    ZoneChangeRequest,
};
use crate::{CardPack, CommandOrigin, MagicCommandMeta, MagicEngine, MagicOutcome};
use vizier_core::{ActorId, ClientCommandId, MatchId};

const HOAR_SHADE: &str = "23c74c42-11bd-4fba-b1cb-93b96f5a11fb";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

struct CostFactsOnly;

impl crate::RecipientHypothesisSource for CostFactsOnly {
    fn sample_root(
        &self,
        _: &CardPack,
        _: &crate::SemanticReferenceGraph,
        _: &crate::recipient::knowledge_batch::RecipientKnowledge,
        _: &std::collections::BTreeMap<PlayerId, crate::SemanticHiddenRights>,
        _: [u8; 32],
    ) -> Result<crate::SemanticRootHypothesis, crate::SimulationError> {
        Err(crate::SimulationError::UnsupportedProfile)
    }

    fn payment_root(
        &self,
        pack: &CardPack,
        graph: &crate::SemanticReferenceGraph,
        knowledge: &crate::recipient::knowledge_batch::RecipientKnowledge,
        rights: &std::collections::BTreeMap<PlayerId, crate::SemanticHiddenRights>,
        _: [u8; 32],
    ) -> Result<crate::RecipientPaymentRoot, crate::SimulationError> {
        crate::RecipientPaymentFacts::from_view(pack, graph, knowledge, rights)
            .map(crate::RecipientPaymentRoot::Facts)
    }
}

fn assert_opaque_payment_prefix(
    engine: &MagicEngine,
    view: &crate::PlayerView,
    source_ids: &[u64],
) {
    let request = view
        .recipient()
        .search_request(&CostFactsOnly, &[], 1, [195; 32]);
    let limits = crate::PaymentPlanningLimits {
        outcome_scope: crate::PaymentOutcomeScope::CostBoundary,
        ..Default::default()
    };
    assert!(
        crate::prepare_recipient_payment_prefix(
            engine.card_pack(),
            &request,
            view.view(),
            source_ids,
            limits,
        )
        .is_ok()
    );
    assert!(matches!(
        crate::prepare_recipient_payment_prefix(
            engine.card_pack(),
            &request,
            view.view(),
            &[u64::MAX],
            limits,
        ),
        Err(crate::SimulationError::InvalidAction)
    ));
}

fn assert_manual_mana_from_opaque_view(
    engine: &MagicEngine,
    projection: &crate::ViewerProjection,
    mana: &crate::game::analysis::RecipientPreparedMana,
) {
    assert!(mana.after.is_ok());
    let mut engine = engine.clone();
    let mut projection = projection.clone();
    let (meta, command) = engine
        .player_view_dispatch(
            &mut projection,
            &mana.action,
            ActorId(1),
            ClientCommandId(2),
        )
        .expect("bind issued mana offer");
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(engine.project(PlayerId(1)).players[0].mana.red, 1);
}

fn metadata(engine: &MagicEngine, command: u64) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::System,
    }
}

fn assert_opaque_exile_view_and_root(engine: &MagicEngine, shade: vizier_content_magic::CardDefId) {
    let opponent_view = engine.project(PlayerId(2));
    let exile = opponent_view
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Exile)
        .expect("exile zone");
    assert_eq!(exile.count, 1);
    assert!(exile.cards.is_empty());
    let opponent_graph = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("opaque face-down exile graph");
    assert!(
        opponent_graph
            .zones
            .iter()
            .flat_map(|zone| &zone.cards)
            .any(|row| matches!(
                &row.representation,
                crate::SemanticRowRepresentation::OpaqueFaceDown(value)
                    if value.rule == super::super::face_down_cast::FACE_DOWN_EXILED_CARD
            ))
    );
    let cursor = crate::recipient::ObservationCursor::new(
        crate::recipient::StreamScope {
            session: engine.match_id().0,
            recipient: PlayerId(2),
            rules: engine.pack.ruleset().hash(),
            content: engine.pack.canonical_hash(),
            schema: crate::recipient::CURSOR_SCHEMA,
        },
        crate::recipient::Position {
            sequence: 0,
            digest: vizier_core::Hash256::ZERO,
        },
    )
    .expect("cursor");
    let mut projection = crate::ViewerProjection::for_player_view(PlayerId(2), 1);
    let player_view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(crate::SemanticLocation {
                region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .expect("opaque exile player view");
    let opaque_handle = player_view
        .recipient()
        .graph()
        .zones
        .iter()
        .flat_map(|zone| &zone.cards)
        .find(|row| row.representation.is_face_down())
        .expect("opaque exile player-view row")
        .handle
        .0;
    let exiled = engine.objects_in(engine.location(ZoneKind::Exile, None))[0];
    assert_eq!(projection.issued_handle(exiled), Some(opaque_handle));
    let next_view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(crate::SemanticLocation {
                region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .expect("repeated opaque exile player view");
    assert!(
        next_view
            .recipient()
            .graph()
            .zones
            .iter()
            .flat_map(|zone| &zone.cards)
            .any(|row| row.handle.0 == opaque_handle && row.representation.is_face_down())
    );
    assert!(
        player_view
            .recipient()
            .graph()
            .zones
            .iter()
            .flat_map(|zone| &zone.cards)
            .any(|row| matches!(
                &row.representation,
                crate::SemanticRowRepresentation::OpaqueFaceDown(_)
            ))
    );
    let opaque = opponent_graph
        .zones
        .iter()
        .flat_map(|zone| &zone.cards)
        .find(|row| row.representation.is_face_down())
        .expect("opaque exile row");
    let mut hypothesis = crate::SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(PlayerId(2)).expect("rights"),
        ..Default::default()
    };
    hypothesis.opaque_cards.insert(opaque.handle, shade);
    for player in [PlayerId(1), PlayerId(2)] {
        let cards = |kind| {
            engine
                .objects_in(engine.location(kind, Some(player)))
                .iter()
                .map(|object| engine.card_definition(*object).expect("card"))
                .collect::<Vec<_>>()
        };
        let mut library = cards(ZoneKind::Library);
        library.reverse();
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(player, cards(ZoneKind::Hand));
    }
    let root = MagicEngine::from_semantic_graph(
        MatchId(*b"face-down-root01"),
        [72; 32],
        engine.pack.clone(),
        &opponent_graph,
        &hypothesis,
    )
    .expect("opaque exile root");
    assert_eq!(
        root.semantic_reference_graph(PlayerId(2))
            .expect("root graph"),
        opponent_graph
    );
}

#[test]
fn face_down_exiled_card_returns_to_hand_revealed_with_its_color() {
    crate::game::morph::tests::assert_only_the_printed_morph_ability_is_a_morph_action();
    crate::game::disguise::tests::disguise_profile_and_special_actions_share_morph_owner();
    let candidates = include_str!("../../../../fixtures/cards/sets/ICE/candidates.jsonl");
    let cards = [HOAR_SHADE, MOUNTAIN]
        .map(|oracle| {
            candidates
                .lines()
                .find(|line| line.contains(&format!(r#""oracle_id":"{oracle}""#)))
                .expect("card fixture")
        })
        .join("\n");
    let pack = CardPack::from_json_lines(&cards).expect("face-down return pack");
    let shade = pack.id_for_oracle(HOAR_SHADE).expect("Hoar Shade");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"face-down-return"),
        [71; 32],
        pack,
        [
            (PlayerId(1), vec![shade, mountain]),
            (PlayerId(2), vec![mountain, mountain]),
        ],
        2,
    )
    .expect("engine");
    let initial = engine.state.clone();
    let card = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(shade))
        .expect("black card in hand");

    let exile_request = ZoneChangeRequest::move_to(
        card,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Exile, None),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let exile_batch = engine.zone_batch(&[exile_request]).expect("exile batch");
    let exiled = exile_batch.transitions[0].successors[0].object.id;
    let mut exile_events = vec![MagicEventKind::ZoneChanged(exile_batch)];
    super::super::face_down_cast::push_exiled_face_down_event(
        engine.rules_query(),
        card,
        &mut exile_events,
    )
    .expect("face-down exile event");
    assert!(matches!(
        engine.commit(
            metadata(&engine, 1),
            RulesSource::Rule(RuleTag(998)),
            exile_events,
        ),
        MagicOutcome::Committed(_)
    ));
    assert_opaque_exile_view_and_root(&engine, shade);

    let hand_request = ZoneChangeRequest::move_to(
        exiled,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Hand, Some(PlayerId(1))),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let hand_batch = engine
        .zone_batch(std::slice::from_ref(&hand_request))
        .expect("hand batch");
    let returned = hand_batch.transitions[0].successors[0].object.id;
    let mut hand_events = Vec::new();
    super::super::face_down_cast::push_exiled_card_hand_knowledge(
        engine.rules_query(),
        &hand_request,
        &mut hand_events,
    )
    .expect("owner knowledge event");
    hand_events.insert(0, MagicEventKind::ZoneChanged(hand_batch));
    assert!(matches!(
        engine.commit(
            metadata(&engine, 2),
            RulesSource::Rule(RuleTag(997)),
            hand_events,
        ),
        MagicOutcome::Committed(_)
    ));

    let returned_state = engine.state.objects().get(returned).expect("returned card");
    assert_eq!(
        returned_state
            .representation
            .card_like()
            .expect("card representation")
            .face
            .face_down,
        None
    );
    assert_eq!(
        engine.recipient_definition(PlayerId(1), returned),
        Some(shade)
    );
    assert!(
        engine
            .rules_query()
            .object_knowledge(PlayerId(1), returned)
            .contains(KnowledgeMask::DEFINITION)
    );
    assert!(engine.colored_discard_cost_object_matches(
        PlayerId(1),
        vizier_content_magic::ManaColor::Black,
        false,
        returned,
    ));
    assert!(!engine.colored_discard_cost_object_matches(
        PlayerId(1),
        vizier_content_magic::ManaColor::Black,
        true,
        returned,
    ));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
    super::exile_tests::assert_night_soil_exiles_two_creatures_from_one_graveyard_before_resolution(
    );
    super::craft::activated_tests::filters_nonlands_with_activated_abilities_and_enforces_the_minimum();
    super::craft::tests::materials_fill_distinct_slots_without_greedy_assignment();
    crate::game::craft::tests::paid_source_is_returned_instead_of_first_material_and_links_survive_restore();
    crate::game::craft::tests::multiple_material_links_have_distinct_occurrences();
    super::crew::tests::assert_crew_requires_distinct_untapped_controlled_creatures_with_enough_combined_power();
    crate::game::saddle::tests::shared_payment_excludes_self_duplicate_tapped_and_foreign_creatures(
    );
    crate::game::equipment_attachment::tests::assert_crew_detaches_only_its_equipment_and_cannot_reattach_until_cleanup();
    crate::game::reconfigure::tests::reconfigure_reattaches_detaches_and_restores_creature_with_replay();
    crate::game::equipment_attachment::tests::assert_protection_detaches_only_matching_equipment_and_replays_for_each_color();
    super::super::library_inspection::assert_inspecting_target_library_top_grants_only_the_viewer_knowledge();
}

fn opaque_opponent_exile_fixture() -> MagicEngine {
    use crate::{PuzzleCard, PuzzleSetup};

    let ice = include_str!("../../../../fixtures/cards/sets/ICE/candidates.jsonl");
    let unlimited = include_str!("../../../../fixtures/cards/unlimited-candidates.jsonl");
    let line = |source: &'static str, oracle: &str| {
        source
            .lines()
            .find(|line| line.contains(&format!(r#""oracle_id":"{oracle}""#)))
            .expect("card fixture")
    };
    let ring_oracle = "6ad8011d-3471-4369-9d68-b264cc027487";
    let pack = CardPack::from_json_lines(
        &[
            line(ice, HOAR_SHADE),
            line(ice, MOUNTAIN),
            line(unlimited, ring_oracle),
        ]
        .join("\n"),
    )
    .expect("opaque payment pack");
    let shade = pack.id_for_oracle(HOAR_SHADE).unwrap();
    let mountain = pack.id_for_oracle(MOUNTAIN).unwrap();
    let ring = pack.id_for_oracle(ring_oracle).unwrap();
    let card = |definition, owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut engine = MagicEngine::new_puzzle(
        MatchId([193; 16]),
        [194; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                card(mountain, PlayerId(1), ZoneKind::Battlefield),
                card(ring, PlayerId(1), ZoneKind::Hand),
                card(shade, PlayerId(2), ZoneKind::Hand),
            ],
        },
    )
    .unwrap();
    let hidden = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))[0];
    let request = ZoneChangeRequest::move_to(
        hidden,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Exile, None),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let batch = engine.zone_batch(&[request]).unwrap();
    let mut events = vec![MagicEventKind::ZoneChanged(batch)];
    super::super::face_down_cast::push_exiled_face_down_event(
        engine.rules_query(),
        hidden,
        &mut events,
    )
    .unwrap();
    assert!(matches!(
        engine.commit(
            metadata(&engine, 1),
            RulesSource::Rule(RuleTag(998)),
            events
        ),
        MagicOutcome::Committed(_)
    ));
    engine
}

#[test]
fn opaque_opponent_exile_keeps_previews_and_manual_payment_actions() {
    use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    use crate::{SemanticLocation, SemanticRegionHandle, ViewerProjection};
    use vizier_core::Hash256;

    let mut engine = opaque_opponent_exile_fixture();
    let viewer = PlayerId(1);
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = ViewerProjection::for_player_view(viewer, 1);
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .expect("opaque payment view");
    assert!(
        view.recipient()
            .graph()
            .zones
            .iter()
            .flat_map(|zone| &zone.cards)
            .any(|row| row.representation.is_face_down())
    );
    let request = view
        .recipient()
        .search_request(&CostFactsOnly, &[], 1, [195; 32]);
    let before = engine.state.canonical_hash();
    let prepared = crate::prepare_recipient_interactions(
        engine.card_pack(),
        &request,
        view.view(),
        crate::PaymentPlanningLimits {
            outcome_scope: crate::PaymentOutcomeScope::CostBoundary,
            ..Default::default()
        },
    )
    .expect("typed preparation despite opaque opponent card");
    let offer = prepared
        .payments
        .iter()
        .find(|offer| offer.action.is_some())
        .expect("manual Sol Ring action");
    assert!(
        offer
            .report
            .as_ref()
            .is_ok_and(|report| report.plan.is_some())
    );
    let mana = prepared.mana.first().expect("issued Mountain mana offer");
    assert_manual_mana_from_opaque_view(&engine, &projection, mana);
    assert_eq!(engine.state.canonical_hash(), before);
    let (meta, command) = engine
        .player_view_dispatch(
            &mut projection,
            offer.action.as_ref().unwrap(),
            ActorId(1),
            ClientCommandId(2),
        )
        .expect("bind manual cast from issued view");
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::SuspendedPayment(_)
    ));
    let pending_view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .expect("manual payment view");
    let pending_request =
        pending_view
            .recipient()
            .search_request(&CostFactsOnly, &[], 1, [195; 32]);
    let pending = crate::prepare_recipient_interactions(
        engine.card_pack(),
        &pending_request,
        pending_view.view(),
        crate::PaymentPlanningLimits {
            outcome_scope: crate::PaymentOutcomeScope::CostBoundary,
            ..Default::default()
        },
    )
    .expect("manual payment remains available");
    assert!(matches!(
        pending.payments.as_slice(),
        [offer] if offer.action.is_none()
            && offer.report.as_ref().is_ok_and(|report| report.plan.is_some())
    ));
    let payment = pending_view.view().payment.as_ref().expect("payment");
    let source_ids = payment
        .sources
        .iter()
        .map(|offer| offer.id)
        .collect::<Vec<_>>();
    assert_eq!(source_ids.len(), 1);
    assert_opaque_payment_prefix(&engine, &pending_view, &source_ids);
    let selection = payment
        .selection(source_ids, |handle| projection.resolve(handle))
        .expect("issued manual source");
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(2),
        actor: ActorId(1),
        player: viewer,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    assert!(matches!(
        engine.submit(
            meta,
            crate::MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.revision,
                choice: crate::ManaPaymentChoice::Pay(selection),
            },
        ),
        MagicOutcome::Committed(_)
    ));
}
