//! Cast timing survives both recipients, payment, wire admission and fresh roots.
use super::*;
use std::collections::BTreeMap;

const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000008511","name":"Generic Recipient Addendum","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Draw a card.\nAddendum — If you cast this spell during your main phase, you gain 4 life."}
{"oracle_id":"00000000-0000-4000-8000-000000008512","name":"Generic Recipient Island","layout":"normal","type_line":"Basic Land — Island","oracle_text":"{T}: Add {U}."}
{"oracle_id":"00000000-0000-4000-8000-000000008513","name":"Generic Recipient Draw Witness","layout":"normal","type_line":"Creature","power":"0","toughness":"1","mana_cost":"{0}"}"#;

type Decks = BTreeMap<PlayerId, Vec<vizier_content_magic::CardDefId>>;

pub(super) fn casting_fact_survives_issued_payment_and_independent_roots() {
    let pack = CardPack::from_json_lines(SOURCE).unwrap();
    let spell = pack.id_for_name("Generic Recipient Addendum").unwrap();
    let land = pack.id_for_name("Generic Recipient Island").unwrap();
    let filler = pack.id_for_name("Generic Recipient Draw Witness").unwrap();
    let cards = [
        (spell, ZoneKind::Hand),
        (land, ZoneKind::Battlefield),
        (filler, ZoneKind::Library),
        (filler, ZoneKind::Library),
    ]
    .into_iter()
    .map(|(definition, zone)| PuzzleCard {
        definition,
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([224; 16]),
        [224; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let decks = BTreeMap::from([
        (PlayerId(1), vec![spell, land, filler, filler]),
        (PlayerId(2), vec![]),
    ]);
    for viewer in [PlayerId(1), PlayerId(2)] {
        round_trip(&engine, viewer, &pack);
    }
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 7);
    let offered = issue(&engine, &mut projection);
    let offer = offered
        .view()
        .actions
        .iter()
        .find(|offer| offer.kind == vizier_magic::VisibleActionKind::CastSpell)
        .unwrap();
    let action = vizier_magic::SimulationAction {
        player: PlayerId(1),
        kind: SimulationActionKind::Cast(vizier_magic::AnalysisHandle(offer.source.unwrap())),
    };
    let (meta, command) = engine
        .player_view_dispatch(&mut projection, &action, ActorId(1), ClientCommandId(1))
        .unwrap();
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::SuspendedPayment(_)
    ));
    for viewer in [PlayerId(1), PlayerId(2)] {
        round_trip(&engine, viewer, &pack);
    }
    let pending = issue(&engine, &mut projection);
    let pending = decode_player_view(&encode_player_view(&pending).unwrap(), &pack).unwrap();
    let report = vizier_magic::plan_recipient_payment(
        &pack,
        &pending
            .recipient()
            .search_request(&decks, &[], 1, [225; 32]),
        vizier_magic::PaymentPlanningLimits {
            outcome_scope: vizier_magic::PaymentOutcomeScope::CostBoundary,
            ..vizier_magic::PaymentPlanningLimits::default()
        },
    )
    .unwrap();
    let plan = report.plan.unwrap();
    let [payment] = plan.decision.steps.as_slice() else {
        panic!("one payment");
    };
    let (meta, command) = engine
        .player_view_dispatch(&mut projection, payment, ActorId(1), ClientCommandId(2))
        .unwrap();
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
    // Each recipient can rebuild the committed stack and independently resolve
    // the spell, including the historical condition rather than just the draw.
    for viewer in [PlayerId(1), PlayerId(2)] {
        let value = round_trip(&engine, viewer, &pack);
        let mut root = rebuild(&value, &pack, &decks);
        resolve(&mut root);
        assert_outcome(&root);
        round_trip(&root, viewer, &pack);
    }
    resolve(&mut engine);
    assert_outcome(&engine);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let value = round_trip(&engine, viewer, &pack);
        let root = rebuild(&value, &pack, &decks);
        assert_outcome(&root);
    }
}

fn round_trip(engine: &MagicEngine, viewer: PlayerId, pack: &CardPack) -> PlayerView {
    let original = view_for(engine, viewer);
    let restored = decode_player_view(&encode_player_view(&original).unwrap(), pack).unwrap();
    assert_eq!(restored, original);
    restored
}

fn rebuild(view: &PlayerView, pack: &CardPack, decks: &Decks) -> MagicEngine {
    let recipient = view.recipient();
    let hypothesis = vizier_magic::sample_root_hypothesis(
        pack,
        recipient.graph(),
        recipient.knowledge(),
        recipient.rights(),
        decks,
        [225; 32],
    )
    .unwrap();
    MagicEngine::from_semantic_graph(
        MatchId([226; 16]),
        [225; 32],
        pack.clone(),
        recipient.graph(),
        &hypothesis,
    )
    .unwrap()
}

fn resolve(engine: &mut MagicEngine) {
    for (player, command) in [(PlayerId(1), 10), (PlayerId(2), 11)] {
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(command),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        };
        assert!(matches!(
            engine.submit(meta, MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
    }
}

fn assert_outcome(engine: &MagicEngine) {
    let view = engine.project(PlayerId(1));
    let player = view
        .players
        .iter()
        .find(|player| player.id == PlayerId(1))
        .unwrap();
    assert_eq!(player.life, 24);
    assert_eq!(player.hand_size, 1);
    assert_eq!(player.library_size, 1);
    assert!(view.stack.is_empty());
}

fn issue(engine: &MagicEngine, projection: &mut ViewerProjection) -> PlayerView {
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
