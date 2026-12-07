//! Both recipients retain casting X across choices, payment, entry and the draw.
use crate::game::hand_discard_player_view_tests::{pass, region, submit, view_roundtrip_and_root};
use mtg::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use mtg::state::{VariableId, ZoneKind};
use mtg::{
    MagicCommand, MagicEngine, MagicOutcome, PlayerView, SimulationAction, SimulationActionKind,
};
use std::collections::BTreeMap;
use vizier_core::{Hash256, MatchId, PlayerId};
use vizier_magic_wire as mtg;

fn paired(engine: &MagicEngine, stage: &str) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        view_roundtrip_and_root(engine, viewer, "ravenous", stage);
    }
}

fn view(engine: &MagicEngine) -> PlayerView {
    let player = PlayerId(1);
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: player,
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
        .player_view(
            &mut mtg::ViewerProjection::for_player_view(player, 7),
            cursor,
            |player, kind| {
                Some(mtg::SemanticLocation {
                    region: mtg::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            },
        )
        .unwrap()
}

pub(crate) fn ravenous_views_roundtrip_casting_x_payment_entry_and_draw() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000f156","name":"Generic Hungry Subject","layout":"normal","mana_cost":"{X}{G}","type_line":"Creature","power":"0","toughness":"1","oracle_text":"Ravenous"}"#;
    let pack = crate::game::hand_discard_player_view_tests::wire_pack(&format!(
        "{}\n{source}",
        crate::game::test_support::CARDS
    ));
    for x in [4_i64, 5] {
        let mut specification = vec![("Generic Hungry Subject", ZoneKind::Hand)];
        specification.extend(std::iter::repeat_n(("Forest", ZoneKind::Battlefield), 6));
        specification.extend(std::iter::repeat_n(("Grizzly Bears", ZoneKind::Library), 2));
        let cards = specification
            .into_iter()
            .map(|(name, zone)| mtg::PuzzleCard {
                definition: pack.id_for_name(name).unwrap(),
                owner: PlayerId(1),
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect::<Vec<_>>();
        let decks = BTreeMap::from([
            (
                PlayerId(1),
                cards.iter().map(|card| card.definition).collect::<Vec<_>>(),
            ),
            (PlayerId(2), Vec::new()),
        ]);
        let mut engine = MagicEngine::new_puzzle(
            MatchId([156; 16]),
            [156; 32],
            pack.clone(),
            &mtg::PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut id = 1;
        paired(&engine, "initial");
        let object = region(&engine, PlayerId(1), ZoneKind::Hand)[0];
        let MagicOutcome::SuspendedVariables(choice) = submit(
            &mut engine,
            &mut id,
            PlayerId(1),
            MagicCommand::CastSpell { object },
        ) else {
            panic!("casting X");
        };
        paired(&engine, "variables");
        let public = view(&engine);
        let prefix = [SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::ChooseVariables(vec![(VariableId(0), x.into())]),
        }];
        let prepared = mtg::prepare_recipient_interactions(
            engine.card_pack(),
            &public
                .recipient()
                .search_request(&decks, &prefix, 1, [156; 32]),
            public.view(),
            mtg::PaymentPlanningLimits {
                outcome_scope: mtg::PaymentOutcomeScope::CostBoundary,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(prepared.payments[0].report.as_ref().unwrap().plan.is_some());
        let outcome = submit(
            &mut engine,
            &mut id,
            PlayerId(1),
            choice.choose(VariableId(0), x.into()).unwrap(),
        );
        let MagicOutcome::SuspendedPayment(payment) = outcome else {
            panic!("payment: {outcome:?}");
        };
        paired(&engine, "payment");
        assert!(matches!(
            submit(
                &mut engine,
                &mut id,
                PlayerId(1),
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: mtg::ManaPaymentChoice::auto_pay(),
                }
            ),
            MagicOutcome::Committed(_)
        ));
        paired(&engine, "spell");
        pass(&mut engine, &mut id);
        pass(&mut engine, &mut id);
        paired(&engine, "entered");
        if x == 5 {
            pass(&mut engine, &mut id);
            pass(&mut engine, &mut id);
        }
        paired(&engine, "resolved");
        assert_eq!(
            region(&engine, PlayerId(1), ZoneKind::Hand).len(),
            usize::from(x == 5)
        );
    }
}

pub(crate) fn directed_attack_views_roundtrip_both_targets_and_captured_pair() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000f508","name":"Generic Combat Guide","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"1","toughness":"1","oracle_text":"When this creature enters, target creature attacks target opponent this turn if able."}"#;
    let pack = crate::game::hand_discard_player_view_tests::wire_pack(&format!(
        "{}\n{source}",
        crate::game::test_support::CARDS
    ));
    for tapped in [false, true] {
        let cards = [
            ("Generic Combat Guide", ZoneKind::Hand, false),
            ("Grizzly Bears", ZoneKind::Battlefield, tapped),
        ]
        .into_iter()
        .map(|(name, zone, tapped)| mtg::PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner: PlayerId(1),
            zone,
            tapped,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
        let mut engine = MagicEngine::new_puzzle(
            MatchId([158; 16]),
            [158; 32],
            pack.clone(),
            &mtg::PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut id = 1;
        paired(&engine, "directed-initial");
        let object = region(&engine, PlayerId(1), ZoneKind::Hand)[0];
        let context = engine.state().active_flow_context().unwrap();
        let attacker = context
            .objects()
            .find(|(_, object)| {
                object
                    .representation
                    .card_like()
                    .and_then(mtg::state::CardLikeRepresentation::card_definition)
                    == pack.id_for_name("Grizzly Bears")
            })
            .unwrap()
            .0;
        assert!(matches!(
            submit(
                &mut engine,
                &mut id,
                PlayerId(1),
                MagicCommand::CastSpell { object }
            ),
            MagicOutcome::Committed(_)
        ));
        pass(&mut engine, &mut id);
        assert!(matches!(
            pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
        let targets = engine.pending_target_decision().expect("entry targets");
        id = engine.pending_command_id().unwrap().0;
        paired(&engine, "directed-targets");
        let command = MagicCommand::ChooseTargets {
            decision_id: targets.id,
            decision_revision: targets.expected_revision,
            groups: vec![
                mtg::TargetSelection {
                    group_id: targets.groups[0].id,
                    targets: vec![mtg::Target::Object(attacker)],
                    divisions: Vec::new(),
                },
                mtg::TargetSelection {
                    group_id: targets.groups[1].id,
                    targets: vec![mtg::Target::Player(PlayerId(2))],
                    divisions: Vec::new(),
                },
            ],
        };
        assert!(matches!(
            submit(&mut engine, &mut id, PlayerId(1), command),
            MagicOutcome::Committed(_)
        ));
        paired(&engine, "directed-announced");
        pass(&mut engine, &mut id);
        pass(&mut engine, &mut id);
        paired(&engine, "directed-created");
        assert_eq!(
            view(&engine).recipient().graph().effects[0].captured.len(),
            2
        );
    }
}
