//! Test the public wire API and independent roots, using the production engine.
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup,
};

fn submit(engine: &mut MagicEngine, id: u64, command: MagicCommand) -> MagicOutcome {
    engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(id),
            actor: ActorId(101),
            player: PlayerId(1),
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        },
        command,
    )
}

fn views(engine: &MagicEngine, stage: &str) {
    let bytes = vizier_magic_wire::encode_checkpoint_bytes(engine);
    let restored = vizier_magic_wire::decode_checkpoint_bytes(&bytes, engine.card_pack().clone())
        .unwrap_or_else(|error| panic!("enlist checkpoint at {stage}: {error:?}"));
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        crate::game::hand_discard_player_view_tests::view_roundtrip_and_root(
            engine, viewer, "enlist", stage,
        );
    }
}

pub(crate) fn enlist_views_roundtrip_and_rebuild_each_declaration_choice() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000001540","name":"Generic Enlist Subject","layout":"normal","type_line":"Creature","oracle_text":"Haste\nEnlist\nEnlist","power":"2","toughness":"5"}
{"oracle_id":"00000000-0000-4000-8000-000000001541","name":"Generic Enlisted Creature","layout":"normal","type_line":"Creature","oracle_text":"Haste","power":"4","toughness":"5"}"#;
    let pack = crate::game::hand_discard_player_view_tests::wire_pack(source);
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: ["Generic Enlist Subject", "Generic Enlisted Creature"]
            .into_iter()
            .map(|name| PuzzleCard {
                definition: pack.id_for_name(name).unwrap(),
                owner: PlayerId(1),
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect(),
    };
    let mut engine = MagicEngine::new_puzzle(MatchId([154; 16]), [154; 32], pack, &setup).unwrap();
    assert_eq!(
        engine
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .phase,
        PhaseKind::PrecombatMain
    );
    views(&engine, "initial");
    let context = engine.state().active_flow_context().unwrap();
    let battlefield = context
        .objects_in(context.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap();
    let (subject, helper) = (battlefield[0], battlefield[1]);
    // Two priority rounds take the scene to the attacker declaration boundary.
    let mut id = 1;
    for _ in 0..2 {
        for player in [PlayerId(1), PlayerId(2)] {
            let meta = MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(id),
                actor: ActorId(100 + u64::from(player.0)),
                player,
                base_revision: engine.state().revision(),
                origin: CommandOrigin::Player,
            };
            assert!(matches!(
                engine.submit(meta, MagicCommand::PassPriority),
                MagicOutcome::Committed(_)
            ));
            id += 1;
        }
    }
    let outcome = submit(
        &mut engine,
        id,
        MagicCommand::DeclareAttackers {
            attackers: vec![subject],
            defender: PlayerId(2),
            bands: Vec::new(),
            attacker_defenders: Vec::new(),
        },
    );
    let MagicOutcome::SuspendedObjectGroup(first) = outcome else {
        panic!("{outcome:?}");
    };
    views(&engine, "first enlist choice");
    let outcome = submit(
        &mut engine,
        id,
        MagicCommand::ChooseObjectGroup {
            decision_id: first.id,
            decision_revision: first.expected_revision,
            objects: vec![helper],
        },
    );
    let MagicOutcome::SuspendedObjectGroup(second) = outcome else {
        panic!("{outcome:?}");
    };
    assert!(!second.candidates.contains(&helper));
    views(&engine, "second enlist choice with public history");
    let outcome = submit(
        &mut engine,
        id,
        MagicCommand::ChooseObjectGroup {
            decision_id: second.id,
            decision_revision: second.expected_revision,
            objects: Vec::new(),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    views(&engine, "reflexive trigger on stack");
    id += 1;
    for player in [PlayerId(1), PlayerId(2)] {
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(id),
            actor: ActorId(100 + u64::from(player.0)),
            player,
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        };
        assert!(matches!(
            engine.submit(meta, MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
        id += 1;
    }
    views(&engine, "resolved power bonus");
}
