use super::*;

pub(super) fn assert_alternative_costs() {
    let source = [
        r#"{"oracle_id":"00000000-0000-4000-8000-0000000007a1","name":"Alternative Owner","layout":"normal","mana_cost":"{1}","type_line":"Instant","oracle_text":"As an additional cost to cast this spell, sacrifice a creature or enchantment or pay {2}.\nYou draw X cards and you lose X life, where X is the number of creatures you control."}"#,
        CARDS,
    ].join("\n");
    assert_wire_boundaries(&source);
    for sacrifice in [true, false] {
        let pack = CardPack::from_json_lines(&source).expect("alternative cost pack");
        let board: &[&str] = if sacrifice {
            &["Body", "Forest"]
        } else {
            &["Body", "Forest", "Forest", "Forest"]
        };
        let mut fixture = Fixture::with_pack(pack, &["Alternative Owner"], board);
        let initial = fixture.engine.state.clone();
        let view = fixture.view();
        let prepared = prepare_recipient_interactions(
            &fixture.engine.pack,
            &view
                .recipient()
                .search_request(&fixture.decks, &[], 1, [6; 32]),
            view.view(),
            PaymentPlanningLimits::default(),
        )
        .expect("provisional preparation");
        let offer = prepared.payments.first().unwrap_or_else(|| {
            panic!(
                "cast offer missing: {:?}; native {:?}",
                view.view().actions,
                fixture.engine.project(PlayerId(1)).actions
            )
        });
        let plan = offer
            .report
            .as_ref()
            .expect("cost preview")
            .plan
            .as_ref()
            .expect("payable alternative");
        if sacrifice {
            let SimulationActionKind::Pay(selection) = &plan.decision.steps[0].kind else {
                panic!("whole Pay")
            };
            assert_eq!(
                selection.sacrifices.len(),
                1,
                "only the sacrifice route is affordable"
            );
        }
        let payment = fixture.cast("Alternative Owner");
        fixture.driver.checkpoint(&fixture.engine);
        let view = fixture.view();
        let projected = view.view().payment.as_ref().expect("payment");
        assert_eq!(projected.sacrifices.len(), 1);
        let id = projected.sacrifices[0].id;
        assert_eq!(projected.sacrifices[0].label, "Sacrifice or pay");
        let before = fixture.engine.serialization_record();
        let quoted = fixture.quote(&[id]).expect("sacrifice quote");
        assert!(quoted.selected.additional_costs_complete);
        assert!(fixture.quote(&[id, id]).is_err());
        let picks = if sacrifice { vec![id] } else { vec![] };
        let report = fixture.plan(&picks).expect("chosen route");
        let plan = report.plan.expect("payment");
        let SimulationActionKind::Pay(selection) = &plan.decision.steps[0].kind else {
            panic!("whole Pay")
        };
        assert_eq!(selection.sacrifices.len(), usize::from(sacrifice));
        let count = if sacrifice { 1 } else { 3 };
        assert_eq!(selection.sources.len(), count);
        assert_eq!(fixture.engine.serialization_record(), before);
        fixture.pay(
            &payment,
            crate::PaymentSelection {
                sources: payment.sources.iter().take(count).copied().collect(),
                sacrifices: if sacrifice {
                    payment.sacrifices.clone()
                } else {
                    vec![]
                },
                ..Default::default()
            },
        );
        fixture.driver.checkpoint(&fixture.engine);
        for player in [PlayerId(1), PlayerId(2)] {
            fixture
                .engine
                .semantic_reference_graph(player)
                .expect("recipient graph after payment");
        }
        assert_eq!(
            MagicEngine::production_replay(initial, fixture.engine.batches()).unwrap(),
            fixture.engine.state
        );
        let before = fixture.engine.state.clone();
        let meta = fixture.driver.meta(&fixture.engine, PlayerId(1));
        let stale = fixture.engine.submit(
            meta,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection::default()),
            },
        );
        assert!(!stale.accepted_boundary());
        assert_eq!(fixture.engine.state, before);
    }
}

// Use the public library instance consumed by the wire crate. Unit-test crate
// types are distinct from that instance across a cyclic dev dependency.
fn assert_wire_boundaries(source: &str) {
    use vizier_magic_wire as wire;
    for sacrifice in [true, false] {
        let compiled = crate::CardPack::from_json_lines(source).unwrap();
        let pack = wire::CardPack::from_compiled_catalog(
            compiled.catalog().clone(),
            compiled.ruleset().clone(),
            compiled.canonical_hash(),
        )
        .unwrap();
        let cards = [
            ("Alternative Owner", wire::state::ZoneKind::Hand),
            ("Body", wire::state::ZoneKind::Battlefield),
            ("Forest", wire::state::ZoneKind::Battlefield),
            ("Forest", wire::state::ZoneKind::Battlefield),
            ("Forest", wire::state::ZoneKind::Battlefield),
        ]
        .map(|(name, zone)| wire::PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner: PlayerId(1),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .to_vec();
        let mut engine = wire::MagicEngine::new_puzzle(
            vizier_core::MatchId([177; 16]),
            [177; 32],
            pack,
            &wire::PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        wire_views(&engine);
        let object = engine
            .state()
            .objects()
            .iter()
            .find_map(|(id, value)| {
                matches!(value.role, wire::state::ObjectRole::ZoneCard).then_some(id)
            })
            .unwrap();
        let outcome = engine.submit(
            wire_meta(&engine, 1),
            wire::MagicCommand::CastSpell { object },
        );
        let wire::MagicOutcome::SuspendedPayment(payment) = outcome else {
            panic!("payment: {outcome:?}")
        };
        wire_views(&engine);
        let checkpoint = wire::encode_checkpoint_bytes(&engine);
        let restored =
            wire::decode_checkpoint_bytes(&checkpoint, engine.card_pack().clone()).unwrap();
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        let outcome = engine.submit(
            wire_meta(&engine, 1),
            wire::MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: wire::ManaPaymentChoice::AutoPay {
                    sacrifices: if sacrifice {
                        payment.sacrifices
                    } else {
                        vec![]
                    },
                },
            },
        );
        assert!(
            matches!(outcome, wire::MagicOutcome::Committed(_)),
            "{outcome:?}"
        );
        wire_views(&engine);
    }
}

fn wire_meta(
    engine: &vizier_magic_wire::MagicEngine,
    command: u64,
) -> vizier_magic_wire::MagicCommandMeta {
    vizier_magic_wire::MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: vizier_core::ClientCommandId(command),
        actor: vizier_core::ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state().revision(),
        origin: vizier_magic_wire::CommandOrigin::Player,
    }
}

fn wire_views(engine: &vizier_magic_wire::MagicEngine) {
    use vizier_magic_wire as wire;
    use wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    for player in [PlayerId(1), PlayerId(2)] {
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
                digest: vizier_core::Hash256::ZERO,
            },
        )
        .unwrap();
        let mut projection = wire::ViewerProjection::for_player_view(player, 9);
        let view = engine
            .player_view(&mut projection, cursor, |owner, kind| {
                Some(wire::SemanticLocation {
                    region: wire::SemanticRegionHandle(u64::from(owner.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            })
            .expect("permitted player view");
        let bytes = wire::encode_player_view(&view).expect("encode permitted view");
        let restored =
            wire::decode_player_view(&bytes, engine.card_pack()).expect("decode permitted view");
        assert_eq!(restored.view(), view.view());
    }
}
