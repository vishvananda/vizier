//! Jump-start keeps issued discard payment and both recipient wire views intact.
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PaymentSelection, PuzzleCard,
    PuzzleSetup, SemanticLocation, SemanticRegionHandle, ViewerProjection,
};

const HOST: &str = "00000000-0000-4000-8000-00000000f133";
const HELPER: &str = "00000000-0000-4000-8000-00000000f134";
const MATCH: MatchId = MatchId([0xf1; 16]);

fn fixture(plain_discard: bool) -> MagicEngine {
    let source = [
        serde_json::json!({"oracle_id":HOST,"name":"Generic Jump-start Subject","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text": if plain_discard { "You gain 1 life.\nYou may cast this card from your graveyard by discarding a card in addition to paying its other costs." } else { "You gain 1 life.\nJump-start" }}),
        serde_json::json!({"oracle_id":HELPER,"name":"Generic Artifact Helper","layout":"normal","type_line":"Artifact Creature","power":"1","toughness":"1","oracle_text":""}),
    ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
    let artifact = crate::game::test_support::oracle_fixture_artifact(&source);
    let pack = vizier_magic_wire::CardPack::from_artifact(&artifact).unwrap();
    let cards = [
        (HOST, ZoneKind::Graveyard),
        (HELPER, ZoneKind::Hand),
        (HELPER, ZoneKind::Hand),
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
        [0xf1; 32],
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

pub(crate) fn jump_start_view_roundtrips_and_issued_discard_payment_completes() {
    for plain_discard in [false, true] {
        assert_issued_discard_payment(plain_discard);
    }
}

fn assert_issued_discard_payment(plain_discard: bool) {
    let mut engine = fixture(plain_discard);
    let mut projections = [
        ViewerProjection::for_player_view(PlayerId(1), 7),
        ViewerProjection::for_player_view(PlayerId(2), 7),
    ];
    roundtrip(&engine, &mut projections);
    let host = engine
        .state()
        .objects()
        .iter()
        .find_map(|(id, object)| {
            (object
                .representation
                .card_like()
                .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                == engine.card_pack().id_for_oracle(HOST))
            .then_some(id)
        })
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
    let discard = engine
        .state()
        .objects()
        .iter()
        .find_map(|(id, object)| {
            (object
                .representation
                .card_like()
                .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                == engine.card_pack().id_for_oracle(HELPER))
            .then_some(id)
        })
        .unwrap();
    let result = issued(
        &mut engine,
        &mut projections[0],
        &MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sacrifices: vec![discard],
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
    let exiled = engine
        .state()
        .objects()
        .iter()
        .filter(|(_, object)| {
            let zone = engine
                .state()
                .active_instance()
                .regions
                .get(object.location.region)
                .unwrap();
            zone.kind == ZoneKind::Exile
        })
        .count();
    assert_eq!(exiled, usize::from(!plain_discard));
}
