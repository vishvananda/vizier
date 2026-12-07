use super::*;
use std::collections::BTreeMap;

const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000e71","name":"Generic Flash Reach Insect","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Insect","oracle_text":"Flash\nThis spell can't be countered.\nReach, protection from blue","power":"2","toughness":"2","keywords":["Reach","Protection","Flash"]}
{"oracle_id":"00000000-0000-4000-8000-000000000e72","name":"Generic Green Land","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"{T}: Add {G}."}"#;

pub(super) fn mixed_clause_survives_recipient_wire_payment_and_independent_root() {
    let pack = CardPack::from_json_lines(SOURCE).unwrap();
    let insect = pack.id_for_name("Generic Flash Reach Insect").unwrap();
    let land = pack.id_for_name("Generic Green Land").unwrap();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([217; 16]),
        [217; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                PuzzleCard {
                    definition: insect,
                    owner: PlayerId(1),
                    zone: ZoneKind::Hand,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
                PuzzleCard {
                    definition: land,
                    owner: PlayerId(1),
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
                PuzzleCard {
                    definition: land,
                    owner: PlayerId(1),
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
            ],
        },
    )
    .unwrap();
    // Keep the source-blind recipe assertions focused on the creature.
    let round_trip = |engine: &MagicEngine, viewer| {
        let original = view_for(engine, viewer);
        let bytes = encode_player_view(&original).unwrap();
        let restored = decode_player_view(&bytes, &pack).unwrap();
        assert_eq!(restored, original);
        restored
    };
    for viewer in [PlayerId(1), PlayerId(2)] {
        round_trip(&engine, viewer);
    }
    let decks = BTreeMap::from([
        (PlayerId(1), vec![insect, land, land]),
        (PlayerId(2), vec![]),
    ]);
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 7);
    let before = issue_view(&engine, &mut projection);
    let cast_offer = before
        .view()
        .actions
        .iter()
        .find(|offer| offer.kind == vizier_magic::VisibleActionKind::CastSpell)
        .unwrap();
    let cast = vizier_magic::SimulationAction {
        player: PlayerId(1),
        kind: SimulationActionKind::Cast(vizier_magic::AnalysisHandle(cast_offer.source.unwrap())),
    };
    let (meta, command) = engine
        .player_view_dispatch(&mut projection, &cast, ActorId(1), ClientCommandId(1))
        .unwrap();
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::SuspendedPayment(_)
    ));
    let submit = |engine: &mut MagicEngine, player: PlayerId, id: u64, command: MagicCommand| {
        engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(id),
                actor: ActorId(u64::from(player.0)),
                player,
                base_revision: engine.state().revision(),
                origin: CommandOrigin::Player,
            },
            command,
        )
    };
    for viewer in [PlayerId(1), PlayerId(2)] {
        let value = round_trip(&engine, viewer);
        if viewer == PlayerId(2) {
            assert!(value.view().payment.is_none());
            assert!(value.recipient().graph().pending_payment.is_none());
        }
    }
    let pending = issue_view(&engine, &mut projection);
    let pending = decode_player_view(&encode_player_view(&pending).unwrap(), &pack).unwrap();
    let report = vizier_magic::plan_recipient_payment(
        &pack,
        &pending
            .recipient()
            .search_request(&decks, &[], 1, [218; 32]),
        vizier_magic::PaymentPlanningLimits {
            outcome_scope: vizier_magic::PaymentOutcomeScope::CostBoundary,
            ..vizier_magic::PaymentPlanningLimits::default()
        },
    )
    .unwrap();
    let plan = report.plan.expect("recipient can pay the issued cast");
    let [pay] = plan.decision.steps.as_slice() else {
        panic!("one payment");
    };
    let (meta, command) = engine
        .player_view_dispatch(&mut projection, pay, ActorId(1), ClientCommandId(99))
        .unwrap();
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
    assert!(
        engine
            .player_view_dispatch(&mut projection, pay, ActorId(1), ClientCommandId(99),)
            .is_err(),
        "a completed payment cannot be replayed"
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        let value = round_trip(&engine, viewer);
        assert_insect_text(&engine, &value, insect);
    }
    for (viewer, id) in [(PlayerId(1), 2), (PlayerId(2), 3)] {
        assert!(matches!(
            submit(&mut engine, viewer, id, MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
    }
    for viewer in [PlayerId(1), PlayerId(2)] {
        let value = round_trip(&engine, viewer);
        assert_insect_text(&engine, &value, insect);
        let recipient = value.recipient();
        let hypothesis = vizier_magic::sample_root_hypothesis(
            &pack,
            recipient.graph(),
            recipient.knowledge(),
            recipient.rights(),
            &decks,
            [218; 32],
        )
        .unwrap();
        let root = MagicEngine::from_semantic_graph(
            MatchId([219; 16]),
            [218; 32],
            pack.clone(),
            recipient.graph(),
            &hypothesis,
        )
        .unwrap();
        assert_insect_text(&root, &round_trip(&root, viewer), insect);
    }
}

fn assert_insect_text(
    engine: &MagicEngine,
    value: &PlayerView,
    insect: vizier_content_magic::CardDefId,
) {
    let handle = value
        .view()
        .battlefield
        .iter()
        .find(|permanent| {
            permanent.definition == vizier_magic::VisiblePermanentDefinition::Card(insect)
        })
        .map(|p| p.handle)
        .or_else(|| {
            value
                .view()
                .stack
                .iter()
                .find(|spell| spell.definition == Some(insect))
                .map(|p| p.handle)
        })
        .unwrap();
    let recipe = &value.text_recipes()[&handle];
    let (blocks, complete) = recipe.render_with(
        engine.card_pack().catalog(),
        engine.card_pack().canonical_hash(),
        &mut vizier_content_magic::RulesTextCache::default(),
    );
    assert!(complete);
    assert_eq!(
        blocks
            .iter()
            .map(|block| block
                .tokens
                .iter()
                .map(|token| token.text.as_str())
                .collect::<String>())
            .collect::<Vec<_>>(),
        [
            "Flash",
            "This spell can't be countered.",
            "Reach, protection from blue"
        ]
    );
    assert!(
        blocks
            .iter()
            .all(|block| block.provenance == VisibleRulesTextProvenance::Printed)
    );
    assert_eq!(blocks[2].ability, None);
}

pub(super) fn issue_view(engine: &MagicEngine, projection: &mut ViewerProjection) -> PlayerView {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: projection.viewer(),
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
    engine
        .player_view(projection, cursor, |player, kind: ZoneKind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap()
}
