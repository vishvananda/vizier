//! Surge's issued action, election and payment use the recipient boundary end to end.
use super::*;
use crate::legend_wire_support::{commit, objects_in};
use std::collections::BTreeMap;
use vizier_magic::{SimulationAction, VisibleActionKind};

const SUBJECT: &str = "00000000-0000-4000-8000-000000007117";
const PRELUDE: &str = "00000000-0000-4000-8000-000000007118";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007117","name":"Generic Surge Wire Subject","layout":"normal","mana_cost":"{9}","type_line":"Creature","oracle_text":"Surge {1}","power":"2","toughness":"3","keywords":["Surge"]}
{"oracle_id":"00000000-0000-4000-8000-000000007118","name":"Generic Prior Wire Spell","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"0","toughness":"1","oracle_text":""}
{"oracle_id":"00000000-0000-4000-8000-000000007119","name":"Generic Wire Land","layout":"normal","type_line":"Land","oracle_text":"{T}: Add {C}."}"#;

fn round_trip(engine: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let original = view_for(engine, viewer);
        let bytes = encode_player_view(&original).unwrap();
        let restored = decode_player_view(&bytes, engine.card_pack()).unwrap();
        assert_eq!(restored, original);
        if viewer == PlayerId(2) {
            assert!(restored.view().mode.is_none());
            assert!(restored.view().payment.is_none());
        }
    }
    let bytes = crate::encode_checkpoint_bytes(engine);
    let restored = crate::decode_checkpoint_bytes(&bytes, engine.card_pack().clone()).unwrap();
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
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

pub(super) fn issued_surge_cast_election_payment_and_views_roundtrip() {
    let a = PlayerId(1);
    let pack = CardPack::from_json_lines(SOURCE).unwrap();
    let subject = pack.id_for_oracle(SUBJECT).unwrap();
    let prelude = pack.id_for_oracle(PRELUDE).unwrap();
    let land = pack.id_for_name("Generic Wire Land").unwrap();
    let cards = [
        (subject, ZoneKind::Hand),
        (prelude, ZoneKind::Hand),
        (land, ZoneKind::Battlefield),
    ]
    .map(|(definition, zone)| PuzzleCard {
        definition,
        owner: a,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .to_vec();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([117; 16]),
        [117; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    round_trip(&engine);
    let mut command_id = 1;
    let earlier = objects_in(&engine, &pack, ZoneKind::Hand, PRELUDE)[0];
    commit(
        &mut engine,
        a,
        &mut command_id,
        MagicCommand::CastSpell { object: earlier },
    );
    for viewer in [a, PlayerId(2)] {
        commit(
            &mut engine,
            viewer,
            &mut command_id,
            MagicCommand::PassPriority,
        );
    }
    let mut projection = ViewerProjection::for_player_view(a, 7);
    let before = issue(&engine, &mut projection);
    let offered = before
        .view()
        .actions
        .iter()
        .find(|offer| offer.kind == VisibleActionKind::CastSpell)
        .expect("surge payable with one land");
    let cast = SimulationAction {
        player: a,
        kind: SimulationActionKind::Cast(vizier_magic::AnalysisHandle(offered.source.unwrap())),
    };
    let (meta, command) = engine
        .player_view_dispatch(
            &mut projection,
            &cast,
            ActorId(1),
            ClientCommandId(command_id),
        )
        .unwrap();
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::SuspendedModes(_)
    ));
    round_trip(&engine);
    let modes = issue(&engine, &mut projection);
    let modes = decode_player_view(&encode_player_view(&modes).unwrap(), &pack).unwrap();
    assert_eq!(
        modes.view().mode.as_ref().unwrap().modes,
        vec![vizier_magic::state::ModeId(2)],
        "one land pays the surge cost alone"
    );
    assert_eq!(
        modes
            .recipient()
            .graph()
            .pending_modes
            .as_ref()
            .unwrap()
            .modes,
        vec![
            vizier_magic::state::ModeId(1),
            vizier_magic::state::ModeId(2)
        ]
    );
    let choose = SimulationAction {
        player: a,
        kind: SimulationActionKind::ChooseModes(vec![vizier_magic::state::ModeId(2)]),
    };
    let (meta, command) = engine
        .player_view_dispatch(
            &mut projection,
            &choose,
            ActorId(1),
            ClientCommandId(command_id),
        )
        .unwrap();
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::SuspendedPayment(_)
    ));
    round_trip(&engine);
    let pending = issue(&engine, &mut projection);
    let pending = decode_player_view(&encode_player_view(&pending).unwrap(), &pack).unwrap();
    let decks = BTreeMap::from([(a, vec![subject, prelude, land]), (PlayerId(2), vec![])]);
    let report = vizier_magic::plan_recipient_payment(
        &pack,
        &pending
            .recipient()
            .search_request(&decks, &[], 1, [117; 32]),
        vizier_magic::PaymentPlanningLimits {
            outcome_scope: vizier_magic::PaymentOutcomeScope::CostBoundary,
            ..Default::default()
        },
    )
    .unwrap();
    let plan = report
        .plan
        .expect("recipient plans surge cost rather than nine mana");
    for action in &plan.decision.steps {
        let (meta, command) = engine
            .player_view_dispatch(
                &mut projection,
                action,
                ActorId(1),
                ClientCommandId(command_id),
            )
            .unwrap();
        assert!(matches!(
            engine.submit(meta, command),
            MagicOutcome::Committed(_)
        ));
    }
    assert!(
        engine
            .player_view_dispatch(
                &mut projection,
                &choose,
                ActorId(1),
                ClientCommandId(command_id)
            )
            .is_err()
    );
    round_trip(&engine);
    command_id += 1;
    for viewer in [a, PlayerId(2)] {
        commit(
            &mut engine,
            viewer,
            &mut command_id,
            MagicCommand::PassPriority,
        );
    }
    round_trip(&engine);
    assert_eq!(
        objects_in(&engine, &pack, ZoneKind::Battlefield, SUBJECT).len(),
        1
    );
}
