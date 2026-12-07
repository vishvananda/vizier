//! Exercise the production wire crate through its re-exported production engine.
//! Keeping these types together avoids the separate lib-test crate identity.
use mtg::state::ZoneKind;
use mtg::{MagicEngine, MagicOutcome, PlayerView, ViewerProjection};
use std::collections::BTreeMap;
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic_wire as mtg;

const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a891","name":"Generic Host","layout":"normal","type_line":"Creature","power":"2","toughness":"4"}
{"oracle_id":"00000000-0000-4000-8000-00000000a892","name":"Generic Armor","layout":"normal","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nUmbra armor"}
{"oracle_id":"00000000-0000-4000-8000-00000000a893","name":"Generic Removal","layout":"normal","type_line":"Instant","mana_cost":"{U}","oracle_text":"Destroy target creature."}
{"oracle_id":"00000000-0000-4000-8000-00000000a894","name":"Generic Island","layout":"normal","type_line":"Basic Land — Island","oracle_text":"{T}: Add {U}."}"#;

fn scene() -> MagicEngine {
    let artifact = crate::game::test_support::oracle_fixture_artifact(SOURCE);
    let pack = vizier_magic_wire::CardPack::from_artifact(&artifact).unwrap();
    let rows = [
        ("Generic Host", PlayerId(1), ZoneKind::Battlefield, None),
        ("Generic Armor", PlayerId(2), ZoneKind::Battlefield, Some(0)),
        ("Generic Armor", PlayerId(2), ZoneKind::Battlefield, Some(0)),
        ("Generic Removal", PlayerId(1), ZoneKind::Hand, None),
        ("Generic Island", PlayerId(1), ZoneKind::Battlefield, None),
        ("Generic Island", PlayerId(1), ZoneKind::Library, None),
        ("Generic Island", PlayerId(2), ZoneKind::Library, None),
    ];
    let cards = rows
        .into_iter()
        .map(|(name, owner, zone, attached_to)| mtg::PuzzleCard {
            definition: pack.id_for_name(name).expect("card"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([91; 16]),
        [91; 32],
        pack,
        &mtg::PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("scene")
}

fn issue(engine: &MagicEngine, projection: &mut ViewerProjection) -> PlayerView {
    use mtg::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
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
    .expect("cursor");
    let view = engine
        .player_view(projection, cursor, |player, kind: ZoneKind| {
            Some(mtg::SemanticLocation {
                region: mtg::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .expect("view");
    let bytes = mtg::encode_player_view(&view).expect("encode");
    let decoded = mtg::decode_player_view(&bytes, engine.card_pack()).expect("decode");
    assert_eq!(view, decoded);
    assert_eq!(mtg::encode_player_view(&decoded).expect("reencode"), bytes);
    decoded
}

fn both(engine: &MagicEngine) {
    for player in [PlayerId(1), PlayerId(2)] {
        issue(engine, &mut ViewerProjection::for_player_view(player, 23));
    }
}

fn action(
    engine: &mut MagicEngine,
    projection: &mut ViewerProjection,
    kind: mtg::SimulationActionKind,
    id: u64,
) -> MagicOutcome {
    let action = mtg::SimulationAction {
        player: projection.viewer(),
        kind,
    };
    let (meta, command) = engine
        .player_view_dispatch(projection, &action, ActorId(1), ClientCommandId(id))
        .expect("issued action");
    engine.submit(meta, command)
}

fn pay(engine: &mut MagicEngine, projection: &mut ViewerProjection) {
    let pack = engine.card_pack().clone();
    let id = |name| pack.id_for_name(name).expect("definition");
    let decks = BTreeMap::from([
        (
            PlayerId(1),
            vec![
                id("Generic Host"),
                id("Generic Removal"),
                id("Generic Island"),
                id("Generic Island"),
            ],
        ),
        (
            PlayerId(2),
            vec![
                id("Generic Armor"),
                id("Generic Armor"),
                id("Generic Island"),
            ],
        ),
    ]);
    let view = issue(engine, projection);
    let report = mtg::plan_recipient_payment(
        &pack,
        &view.recipient().search_request(&decks, &[], 1, [92; 32]),
        mtg::PaymentPlanningLimits {
            outcome_scope: mtg::PaymentOutcomeScope::CostBoundary,
            ..mtg::PaymentPlanningLimits::default()
        },
    )
    .expect("recipient planner");
    let plan = report.plan.expect("payable");
    for step in plan.decision.steps {
        issue(engine, projection);
        assert!(matches!(
            action(engine, projection, step.kind, 99),
            MagicOutcome::Committed(_)
        ));
    }
}

pub(super) fn issued_choices_and_payment_round_trip() {
    let mut engine = scene();
    both(&engine);
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 23);
    let view = issue(&engine, &mut projection);
    let cast = view
        .view()
        .actions
        .iter()
        .find(|offer| offer.kind == mtg::VisibleActionKind::CastSpell)
        .expect("cast");
    assert!(matches!(
        action(
            &mut engine,
            &mut projection,
            mtg::SimulationActionKind::Cast(mtg::AnalysisHandle(cast.source.expect("source"))),
            1
        ),
        MagicOutcome::Suspended(_)
    ));
    both(&engine);
    let view = issue(&engine, &mut projection);
    let host = engine
        .card_pack()
        .id_for_name("Generic Host")
        .expect("host");
    let target = view
        .view()
        .battlefield
        .iter()
        .find(|row| row.definition == mtg::VisiblePermanentDefinition::Card(host))
        .expect("target")
        .handle;
    assert!(matches!(
        action(
            &mut engine,
            &mut projection,
            mtg::SimulationActionKind::ChooseTarget(mtg::SimulationTarget::Card(
                mtg::AnalysisHandle(target)
            )),
            2
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    both(&engine);
    pay(&mut engine, &mut projection);
    for (player, id) in [(PlayerId(1), 3), (PlayerId(2), 4)] {
        let meta = mtg::MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(id),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state().revision(),
            origin: mtg::CommandOrigin::Player,
        };
        let outcome = engine.submit(meta, mtg::MagicCommand::PassPriority);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "{outcome:?}"
        );
    }
    both(&engine);
    let restored = mtg::decode_checkpoint_bytes(
        &mtg::encode_checkpoint_bytes(&engine),
        engine.card_pack().clone(),
    )
    .expect("paused wire checkpoint");
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    let view = issue(&engine, &mut projection);
    let choice = view
        .recipient()
        .graph()
        .pending_object_choice
        .as_ref()
        .expect("destruction continuation");
    let selected = choice.candidates[0];
    let kind = mtg::SimulationActionKind::ChooseObject(selected);
    assert!(matches!(
        action(&mut engine, &mut projection, kind.clone(), 5),
        MagicOutcome::Committed(_)
    ));
    assert!(
        engine
            .player_view_dispatch(
                &mut projection,
                &mtg::SimulationAction {
                    player: PlayerId(1),
                    kind
                },
                ActorId(1),
                ClientCommandId(5)
            )
            .is_err(),
        "stale choice"
    );
    both(&engine);
    let final_view = issue(&engine, &mut projection);
    let armor = engine
        .card_pack()
        .id_for_name("Generic Armor")
        .expect("armor");
    assert_eq!(
        final_view
            .view()
            .battlefield
            .iter()
            .filter(|row| row.definition == mtg::VisiblePermanentDefinition::Card(armor))
            .count(),
        1
    );
}
