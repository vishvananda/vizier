//! Public wire and issued payment bindings for a composed casting cost.
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{ObjectRole, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PaymentSelection, PuzzleCard,
    PuzzleSetup, SemanticLocation, SemanticRegionHandle, ViewerProjection,
};

const HOST: &str = "00000000-0000-4000-8000-00000000fc81";
const HELPER: &str = "00000000-0000-4000-8000-00000000fc82";
const MATCH: MatchId = MatchId([0xfc; 16]);

fn fixture() -> MagicEngine {
    let source = [
        serde_json::json!({"oracle_id":HOST,"name":"Generic Waterbend Cast Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"4","toughness":"5","oracle_text":"As an additional cost to cast this spell, waterbend {2}.\nFlying, ward {2}","keywords":["Flying","Ward","Waterbend"]}),
        serde_json::json!({"oracle_id":HELPER,"name":"Generic Artifact Helper","layout":"normal","type_line":"Artifact Creature","power":"1","toughness":"1","oracle_text":""}),
    ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
    let artifact = crate::game::test_support::oracle_fixture_artifact(&source);
    let pack = vizier_magic_wire::CardPack::from_artifact(&artifact).unwrap();
    let cards = [
        (HOST, ZoneKind::Hand),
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
        MATCH,
        [0xfc; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn roundtrip(engine: &MagicEngine, projections: &mut [ViewerProjection; 2]) {
    for projection in projections {
        let viewer = projection.viewer();
        let cursor = ObservationCursor::new(
            StreamScope {
                session: MATCH.0,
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
        let view = engine
            .player_view(projection, cursor, |player, kind| {
                Some(SemanticLocation {
                    region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            })
            .unwrap();
        let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
        let decoded = vizier_magic_wire::decode_player_view(&bytes, engine.card_pack()).unwrap();
        assert_eq!(decoded, view);
        if let Some(payment) = &decoded.view().payment {
            assert!(payment.sources.iter().all(|offer| offer.ability
                == "Tap artifact or creature for waterbend"
                && offer.output == "Pay {1}"));
        }
        if decoded.recipient().graph().pending {
            assert_eq!(
                decoded.recipient().graph().pending_payment.is_some(),
                viewer == PlayerId(1)
            );
        }
    }
}

fn issued(
    engine: &mut MagicEngine,
    projection: &mut ViewerProjection,
    command: &MagicCommand,
    command_id: u64,
) -> MagicOutcome {
    let action = engine
        .player_view_action_for_command(projection, projection.viewer(), command)
        .unwrap_or_else(|error| panic!("binding {command:?}: {error:?}"));
    let (meta, command) = engine
        .player_view_dispatch(
            projection,
            &action,
            ActorId(101),
            ClientCommandId(command_id),
        )
        .unwrap();
    engine.submit(meta, command)
}

pub(super) fn waterbend_cast_view_roundtrips_and_issued_payment_completes() {
    let mut engine = fixture();
    let mut projections = [
        ViewerProjection::for_player_view(PlayerId(1), 7),
        ViewerProjection::for_player_view(PlayerId(2), 7),
    ];
    roundtrip(&engine, &mut projections);
    let host = engine
        .state()
        .objects()
        .iter()
        .find_map(|(id, object)| matches!(object.role, ObjectRole::ZoneCard).then_some(id))
        .unwrap();
    let outcome = issued(
        &mut engine,
        &mut projections[0],
        &MagicCommand::CastSpell { object: host },
        1,
    );
    let MagicOutcome::SuspendedPayment(pending) = outcome else {
        panic!("{outcome:?}")
    };
    roundtrip(&engine, &mut projections);
    let result = issued(
        &mut engine,
        &mut projections[0],
        &MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sources: pending.sources.clone(),
                ..Default::default()
            }),
        },
        1,
    );
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    roundtrip(&engine, &mut projections);
    for (index, player) in [0, 1].into_iter().enumerate() {
        let result = issued(
            &mut engine,
            &mut projections[player],
            &MagicCommand::PassPriority,
            2 + index as u64,
        );
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    }
    roundtrip(&engine, &mut projections);
    assert_eq!(engine.state().objects().iter().filter(|(_, object)| matches!(&object.role,ObjectRole::Permanent(permanent) if permanent.tapped)).count(),2);
}
