//! A typed entry choice survives private persistence and both recipient roots.
use super::*;
use std::collections::BTreeMap;
use vizier_magic::{RecipientHypothesisSource, SimulationError};

const ORACLE: &str = "00000000-0000-4000-8000-000000000965";

fn engine() -> (CardPack, MagicEngine) {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000965","name":"Generic Tribal Veil","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"As this enchantment enters, choose a creature type.\nAs this enchantment enters, choose a color.\nCreatures of the chosen type have fear."}"#;
    let pack = CardPack::from_json_lines(source).unwrap();
    let card = pack.id_for_oracle(ORACLE).unwrap();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [12; 32],
        pack.clone(),
        [(PlayerId(1), vec![card; 2]), (PlayerId(2), vec![card; 2])],
        1,
    )
    .unwrap();
    (pack, engine)
}

fn submit(
    engine: &mut MagicEngine,
    player: PlayerId,
    id: u64,
    command: MagicCommand,
) -> MagicOutcome {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(id),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    engine.submit(meta, command)
}

fn root(pack: &CardPack, view: &PlayerView) -> Result<MagicEngine, SimulationError> {
    let card = pack.id_for_oracle(ORACLE).unwrap();
    let decks = BTreeMap::from([(PlayerId(1), vec![card; 2]), (PlayerId(2), vec![card; 2])]);
    let recipient = view.recipient();
    let hypothesis = decks.sample_root(
        pack,
        recipient.graph(),
        recipient.knowledge(),
        recipient.rights(),
        [18; 32],
    )?;
    MagicEngine::from_semantic_graph(
        MatchId([18; 16]),
        [18; 32],
        pack.clone(),
        recipient.graph(),
        &hypothesis,
    )
}

fn verify_views(pack: &CardPack, engine: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let view = view_for(engine, viewer);
        let bytes = encode_player_view(&view).unwrap();
        let restored = decode_player_view(&bytes, pack).unwrap();
        assert_eq!(restored, view);
        let root = root(pack, &restored).unwrap();
        let graph = root.semantic_reference_graph(viewer).unwrap();
        let expected = view.recipient().graph();
        assert_eq!(graph.pending_entry_values, expected.pending_entry_values);
        assert_eq!(graph.players, expected.players);
        assert_eq!(graph.battlefield.len(), expected.battlefield.len());
        for (actual, expected) in graph.battlefield.iter().zip(&expected.battlefield) {
            assert_eq!(actual.designations, expected.designations);
            assert_eq!(actual.characteristics, expected.characteristics);
            assert_eq!(actual.owner, expected.owner);
        }
        if engine.pending_mode_decision().is_some() {
            if viewer == PlayerId(1) {
                assert!(restored.view().mode.is_some());
            } else {
                assert!(restored.view().mode.is_none());
            }
        }
    }
}

pub(super) fn creature_type_pending_and_committed_values_round_trip() {
    let (pack, mut engine) = engine();
    verify_views(&pack, &engine);
    let spell = engine
        .state()
        .active_objects()
        .find_map(|(id, object)| {
            (engine
                .state()
                .root_instance()
                .regions
                .get(object.location.region)
                .unwrap()
                .scope
                == crate::state::RegionScope::Player(PlayerId(1))
                && engine
                    .state()
                    .root_instance()
                    .regions
                    .get(object.location.region)
                    .unwrap()
                    .kind
                    == ZoneKind::Hand)
                .then_some(id)
        })
        .unwrap();
    assert!(matches!(
        submit(
            &mut engine,
            PlayerId(1),
            1,
            MagicCommand::CastSpell { object: spell }
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        submit(&mut engine, PlayerId(1), 2, MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        submit(&mut engine, PlayerId(2), 3, MagicCommand::PassPriority),
        MagicOutcome::SuspendedModes(_)
    ));
    verify_views(&pack, &engine);
    let pending = engine.pending_mode_decision().unwrap();
    assert_eq!(
        pending.modes.len(),
        vizier_content_magic::CREATURE_SUBTYPES.lines().count()
    );
    let elf = pack.catalog().registries.subtypes.id_for("Elf").unwrap();
    let command = pending
        .choose_one(vizier_magic::state::ModeId(elf.index() + 1))
        .unwrap();
    let mut checkpoint =
        crate::decode_checkpoint_bytes(&crate::encode_checkpoint_bytes(&engine), pack.clone())
            .unwrap();
    assert_eq!(
        checkpoint.serialization_record(),
        engine.serialization_record()
    );
    let outcome = submit(&mut engine, PlayerId(1), 3, command.clone());
    assert_eq!(submit(&mut checkpoint, PlayerId(1), 3, command), outcome);
    assert!(matches!(outcome, MagicOutcome::SuspendedModes(_)));
    // The authority's second prompt carries its first, typed creature choice.
    let view = view_for(&engine, PlayerId(1));
    assert_eq!(
        view.recipient()
            .graph()
            .pending_entry_values
            .as_ref()
            .unwrap()
            .chosen,
        vec![Some(vizier_magic::SemanticEntryValue::CreatureType(elf))]
    );
    let bytes = encode_player_view(&view).unwrap();
    let restored = decode_player_view(&bytes, &pack).unwrap();
    assert_eq!(restored, view);
    let restored_root = root(&pack, &restored).unwrap();
    assert_eq!(
        restored_root.semantic_reference_graph(PlayerId(1)).unwrap(),
        *view.recipient().graph()
    );
    let pending = engine.pending_mode_decision().unwrap();
    let command = pending.choose_one(vizier_magic::state::ModeId(3)).unwrap();
    assert!(matches!(
        submit(&mut engine, PlayerId(1), 3, command),
        MagicOutcome::Committed(_)
    ));
    let checkpoint =
        crate::decode_checkpoint_bytes(&crate::encode_checkpoint_bytes(&engine), pack.clone())
            .unwrap();
    assert_eq!(
        checkpoint.serialization_record(),
        engine.serialization_record()
    );
    verify_views(&pack, &engine);
    let permanent = engine
        .state()
        .active_objects()
        .find_map(|(id, object)| {
            (engine
                .state()
                .root_instance()
                .regions
                .get(object.location.region)
                .unwrap()
                .kind
                == ZoneKind::Battlefield)
                .then_some(id)
        })
        .unwrap();
    assert!(
        engine
            .state()
            .objects()
            .get(permanent)
            .unwrap()
            .designations
            .iter()
            .any(
                |value| value.kind == vizier_magic::state::CHOSEN_CREATURE_TYPE_DESIGNATION
                    && value.value == vizier_magic::state::TypedValue::CreatureType(elf)
            )
    );
}

pub(super) fn creature_type_wire_refuses_missing_ids_and_unknown_entry_domains() {
    let value =
        crate::state::TypedValue::CreatureType(vizier_content_magic::SubtypeId::from_index(7));
    assert_eq!(
        super::super::super::domain_codec::decode_typed(
            super::super::super::domain_codec::encode_typed(&value)
        )
        .unwrap(),
        value
    );
    assert!(
        super::super::super::domain_codec::decode_typed(
            vizier_protocol::vizier::mtg::v2::TypedValue { kind: None }
        )
        .is_err()
    );
    assert!(vizier_rules::EntryValueKind::from_tag(255).is_none());
}
