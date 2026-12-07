//! The public wire crate uses the production engine, rather than lib-test types.
use super::hand_discard_player_view_tests::{pass, view_roundtrip_and_root, wire_pack};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire as wire;
use wire::state::{PhaseKind, ZoneKind};
use wire::{MagicCommand, MagicOutcome, ViewerProjection};

pub(super) fn issued_land_play() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000007733","name":"Generic Graveyard Land Host","layout":"normal","type_line":"Artifact","oracle_text":"You may play lands from your graveyard."}
{"oracle_id":"00000000-0000-4000-8000-000000007734","name":"Generic Graveyard Land","layout":"normal","type_line":"Land","oracle_text":"{T}: Add {G}."}"#;
    let pack = wire_pack(source);
    let a = PlayerId(1);
    let b = PlayerId(2);
    let cards = [
        ("Generic Graveyard Land Host", a, ZoneKind::Battlefield),
        ("Generic Graveyard Land", a, ZoneKind::Graveyard),
        ("Generic Graveyard Land", b, ZoneKind::Graveyard),
        ("Generic Graveyard Land", a, ZoneKind::Library),
        ("Generic Graveyard Land", b, ZoneKind::Library),
    ]
    .map(|(name, owner, zone)| wire::PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .to_vec();
    let mut engine = wire::MagicEngine::new_puzzle(
        MatchId([74; 16]),
        [74; 32],
        pack,
        &wire::PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while engine
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
        || engine
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    for viewer in [a, b] {
        view_roundtrip_and_root(&engine, viewer, "graveyard-land", "initial");
    }
    let land = super::hand_discard_player_view_tests::region(&engine, a, ZoneKind::Graveyard)[0];
    let other = super::hand_discard_player_view_tests::region(&engine, b, ZoneKind::Graveyard)[0];
    let mut projection = ViewerProjection::for_player_view(a, 7);
    assert!(
        engine
            .player_view_action_for_command(
                &mut projection,
                a,
                &MagicCommand::PlayLand { object: other }
            )
            .is_err()
    );
    let action = engine
        .player_view_action_for_command(
            &mut projection,
            a,
            &MagicCommand::PlayLand { object: land },
        )
        .expect("issued graveyard land action");
    let (meta, command) = engine
        .player_view_dispatch(&mut projection, &action, ActorId(101), ClientCommandId(id))
        .unwrap();
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
    assert!(
        engine
            .player_view_dispatch(
                &mut projection,
                &action,
                ActorId(101),
                ClientCommandId(id + 1)
            )
            .is_err(),
        "stale action refused"
    );
    for viewer in [a, b] {
        view_roundtrip_and_root(&engine, viewer, "graveyard-land", "played");
    }
}
