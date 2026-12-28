//! Cast-time waterbend uses the same bounded assistance and atomic payment owner.
use super::*;
use crate::game::in_flight::InFlightSubject;
use crate::game::test_support::{Driver, object_in, recipient_truth};
use crate::{
    CardPack, MagicCommand, MagicOutcome, ManaPaymentChoice, PaymentSelection, PuzzleCard,
    PuzzleSetup,
};
use vizier_core::MatchId;

const HOST: &str = "00000000-0000-4000-8000-00000000fc81";
const HELPER: &str = "00000000-0000-4000-8000-00000000fc82";

fn fixture(base_cost: &str) -> MagicEngine {
    let source = [
        serde_json::json!({"oracle_id":HOST,"name":"Generic Waterbend Cast Subject","layout":"normal","mana_cost":base_cost,"type_line":"Creature","power":"4","toughness":"5","oracle_text":"As an additional cost to cast this spell, waterbend {2}.\nFlying, ward {2}","keywords":["Flying","Ward","Waterbend"]}),
        serde_json::json!({"oracle_id":HELPER,"name":"Generic Fresh Helper","layout":"normal","type_line":"Artifact Creature","power":"1","toughness":"1","oracle_text":""}),
    ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
    let pack = CardPack::from_json_lines(&source).unwrap();
    let cards = [
        (HOST, ZoneKind::Hand),
        (HELPER, ZoneKind::Battlefield),
        (HELPER, ZoneKind::Battlefield),
        (HELPER, ZoneKind::Battlefield),
    ]
    .map(|(id, zone)| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .to_vec();
    MagicEngine::new_puzzle(
        MatchId([0xfc; 16]),
        [0xfc; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

pub(super) fn casting_helpers_pay_only_the_additional_component() {
    for cost in ["{1}", "{U}", "{C}"] {
        let mut engine = fixture(cost);
        let initial = engine.state.clone();
        let host = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, HOST);
        let subject = InFlightSubject::Cast(host);
        assert_eq!(casting_cost(&engine, subject), Some(2));
        assert_eq!(available(&engine, PlayerId(1), subject).len(), 3);
        let result = Driver::new().submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: host },
            String::new(),
        );
        assert!(!result.accepted_boundary(), "base cost {cost}: {result:?}");
        assert_eq!(engine.state, initial);
    }
}

pub(super) fn casting_helpers_commit_with_recipient_roots_checkpoint_and_replay() {
    let mut engine = fixture("{0}");
    let initial = engine.state.clone();
    let player = PlayerId(1);
    let host = object_in(&engine, Some(player), ZoneKind::Hand, HOST);
    let subject = InFlightSubject::Cast(host);
    let helpers = available(&engine, player, subject)
        .into_iter()
        .take(2)
        .collect::<Vec<_>>();
    assert_eq!(helpers.len(), 2);
    assert_roots(&engine);
    let mut driver = Driver::new();
    let outcome = driver.submit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object: host },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(pending) = outcome else {
        panic!("{outcome:?}")
    };
    driver.checkpoint(&engine);
    assert_roots(&engine);
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sources: helpers,
                ..Default::default()
            }),
        },
    );
    driver.checkpoint(&engine);
    assert_roots(&engine);
    driver.resolve(&mut engine);
    driver.checkpoint(&engine);
    assert_roots(&engine);
    assert_eq!(
        engine.state,
        MagicEngine::production_replay(initial, engine.batches()).unwrap()
    );
    let resolved = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    assert_eq!(
        engine.state.objects().get(resolved).unwrap().location,
        engine.location(ZoneKind::Battlefield, None)
    );
}

fn assert_roots(engine: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let mut projection = crate::ViewerProjection::for_player_view(viewer, 7);
        let cursor = crate::recipient::ObservationCursor::new(
            crate::recipient::StreamScope {
                session: engine.match_id().0,
                recipient: viewer,
                rules: engine.card_pack().ruleset().hash(),
                content: engine.card_pack().canonical_hash(),
                schema: crate::recipient::CURSOR_SCHEMA,
            },
            crate::recipient::Position {
                sequence: 0,
                digest: vizier_core::Hash256::ZERO,
            },
        )
        .unwrap();
        let view = engine
            .player_view(&mut projection, cursor, |player, kind| {
                Some(crate::SemanticLocation {
                    region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            })
            .unwrap();
        assert_eq!(view.view().viewer, viewer);
        if graph.pending && graph.pending_payment.is_none() {
            assert_eq!(viewer, PlayerId(2));
            assert!(
                MagicEngine::from_semantic_graph_with_bindings(
                    MatchId([0xfc; 16]),
                    [0xfc; 32],
                    engine.pack.clone(),
                    &graph,
                    &recipient_truth(engine, &graph)
                )
                .is_err(),
                "private payment must not be reconstructed by the other player"
            );
            continue;
        }
        let (root, _) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([0xfc; 16]),
            [0xfc; 32],
            engine.pack.clone(),
            &graph,
            &recipient_truth(engine, &graph),
        )
        .unwrap_or_else(|error| {
            panic!(
                "viewer {viewer:?}, payment {:?}: {error:?}",
                graph.pending_payment
            )
        });
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
    }
}

#[test]
fn payable_mana_memo_distinguishes_optional_waterbend_form_previews() {
    use crate::game::in_flight::InFlightAction;
    use crate::game::{CommandOrigin, MagicCommandMeta};
    use crate::state::{ModeId, StackChoices};
    use vizier_core::{ActorId, ClientCommandId};

    let source = [
        serde_json::json!({"oracle_id":HOST,"name":"Optional Waterbend Test","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Sorcery","oracle_text":"As an additional cost to cast this spell, you may waterbend {4}.\nAll creatures get -2/-2 until end of turn. If this spell's additional cost was paid, you gain 1 life.","keywords":["Waterbend"]}),
        serde_json::json!({"oracle_id":HELPER,"name":"Waterbend Helper","layout":"normal","type_line":"Artifact Creature","power":"1","toughness":"1","oracle_text":""}),
    ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
    let pack = CardPack::from_json_lines(&source).expect("optional waterbend pack");
    let cards = [(HOST, ZoneKind::Hand), (HELPER, ZoneKind::Battlefield)]
        .map(|(id, zone)| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner: PlayerId(1),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .to_vec();
    let engine = MagicEngine::new_puzzle(
        MatchId([0xe7; 16]),
        [0xe7; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let player = PlayerId(1);
    let host = object_in(&engine, Some(player), ZoneKind::Hand, HOST);
    let subject = InFlightSubject::Cast(host);
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(0),
        actor: ActorId(1),
        player,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    let preview = |mode| {
        let mut action = InFlightAction::for_subject_modes(
            &engine.state,
            meta,
            subject,
            1,
            1,
            vec![ModeId(1), ModeId(2)],
        )
        .unwrap();
        action
            .begin_payment(StackChoices {
                modes: vec![ModeId(mode)],
                ..StackChoices::default()
            })
            .unwrap();
        let mut candidate = engine.clone();
        candidate.in_flight = Some(action);
        candidate
    };
    let declined = preview(1);
    let paid = preview(2);
    let none = crate::game::payment_memo::key_for(&engine, player, subject, &[]);
    let declined_key = crate::game::payment_memo::key_for(&declined, player, subject, &[]);
    let paid_key = crate::game::payment_memo::key_for(&paid, player, subject, &[]);
    assert_ne!(none, declined_key);
    assert_ne!(declined_key, paid_key);
    assert_eq!(casting_cost(&declined, subject), None);
    assert_eq!(casting_cost(&paid, subject), Some(4));
    let without = declined.payable_mana_abilities_before_instruction(player, subject, &[]);
    let with = paid.payable_mana_abilities_before_instruction(player, subject, &[]);
    assert!(!without.iter().any(|activation| is_waterbend(*activation)));
    assert_eq!(
        with.iter()
            .filter(|activation| is_waterbend(**activation))
            .count(),
        1
    );
    assert_eq!(
        declined.payable_mana_abilities_before_instruction(player, subject, &[]),
        without
    );
    assert_eq!(
        paid.payable_mana_abilities_before_instruction(player, subject, &[]),
        with
    );
}
