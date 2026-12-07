use super::*;
use crate::state::{
    DamageState, ObjectRole, PermanentState, RegionPlacement, ZoneChangeRequest, ZoneKind,
};
use crate::{CardPack, MagicCommand};
use vizier_core::{MatchId, ObjectId, PlayerId};

fn fresh() -> MagicEngine {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/semantic-setup.jsonl"
    )))
    .unwrap();
    let cards = (971..=974)
        .map(|suffix| {
            pack.id_for_oracle(&format!("00000000-0000-4000-8000-{suffix:012}"))
                .unwrap()
        })
        .collect::<Vec<_>>();
    MagicEngine::new(
        MatchId([91; 16]),
        [91; 32],
        pack,
        [(PlayerId(1), cards.clone()), (PlayerId(2), cards)],
    )
    .unwrap()
}

fn place(setup: &mut SemanticSetup, suffix: u32, damage: i64) -> ObjectId {
    place_for(setup, suffix, damage, PlayerId(1))
}

fn place_for(setup: &mut SemanticSetup, suffix: u32, damage: i64, player: PlayerId) -> ObjectId {
    let engine = setup.engine();
    let definition = engine
        .pack
        .id_for_oracle(&format!("00000000-0000-4000-8000-{suffix:012}"))
        .unwrap();
    let card = engine
        .objects_in(engine.location(ZoneKind::Library, Some(player)))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(definition))
        .unwrap();
    let time = engine.state.next_timestamp;
    let request = ZoneChangeRequest::move_to(
        card,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Battlefield, None),
        RegionPlacement::Top,
        ObjectRole::Permanent(PermanentState {
            base_controller: player,
            controlled_since: time,
            tapped: false,
            tap_state_epoch: time,
            phased_out: false,
            damage: DamageState {
                marked: damage.into(),
                deathtouch_sources: Vec::new(),
                last_marked_at: (damage > 0).then_some(engine.state.next_event),
            },
            battlefield_timestamp: time,
            last_declared_attacker_turn: None,
        }),
    );
    let batch = engine.zone_batch(&[request]).unwrap();
    let successor = batch.transitions[0].successors[0].object.id;
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .unwrap();
    successor
}

#[test]
fn semantic_setup_installs_support_before_state_based_actions() {
    for mode in [
        crate::ExecutionMode::Production,
        crate::ExecutionMode::Search,
        crate::ExecutionMode::Checked,
    ] {
        check_supported_setup(mode);
    }
}

fn check_supported_setup(mode: crate::ExecutionMode) {
    let mut source = fresh();
    source.set_execution_mode(mode);
    let mut setup = SemanticSetup::new(source.clone()).unwrap();
    let bear = place(&mut setup, 971, 2);
    assert!(setup.engine().state.objects().get(bear).is_some());
    place(&mut setup, 972, 0);
    let engine = setup.finish().unwrap();
    assert_eq!(engine.execution_mode, mode);
    let view = engine.project(PlayerId(1));
    let creature = view
        .battlefield
        .iter()
        .find(|card| card.power == Some(2))
        .unwrap();
    assert_eq!((creature.toughness, creature.damage), (Some(4), 2));
    assert!(engine.state.objects().get(bear).is_some());
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .is_empty()
    );

    // The same unsupported damage is processed normally once construction ends.
    let mut unsupported = SemanticSetup::new(source).unwrap();
    let doomed = place(&mut unsupported, 971, 2);
    let engine = unsupported.finish().unwrap();
    assert_eq!(engine.execution_mode, mode);
    assert!(engine.state.objects().get(doomed).is_none());
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .len(),
        1
    );
}

#[test]
fn semantic_setup_does_not_fabricate_historical_entry_triggers() {
    let mut setup = SemanticSetup::new(fresh()).unwrap();
    let fragile = place(&mut setup, 974, 0);
    let aura = place(&mut setup, 973, 0);
    let attachment =
        crate::game::aura_resolution::attachment_event(setup.engine(), aura, fragile).unwrap();
    setup.stage(vec![attachment]).unwrap();
    let engine = setup.finish().unwrap();
    let view = engine.project(PlayerId(1));
    assert!(view.stack.is_empty());
    let creature = view
        .battlefield
        .iter()
        .find(|card| card.power == Some(1))
        .unwrap();
    assert_eq!(creature.toughness, Some(2));
    assert!(
        !creature.tapped,
        "initialization must not replay the Aura's entry trigger"
    );
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 20);
    // Initial records and the final boundary still use the normal restore validator.
    if let Err(error) =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
    {
        panic!("restore initialized state: {error:?}");
    }
}

#[test]
fn semantic_setup_rejects_nonfresh_engines_and_poisoned_partial_state() {
    let mut engine = fresh();
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    assert!(matches!(
        engine.submit(meta, MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        SemanticSetup::new(engine),
        Err(SemanticSetupError::NotFresh)
    ));
    let mut setup = SemanticSetup::new(fresh()).unwrap();
    let before = setup.engine().serialization_record();
    let game = setup.engine().state.active_game_id();
    let valid = MagicEventKind::LifeChanged {
        game,
        player: PlayerId(1),
        before: 20.into(),
        after: 19.into(),
    };
    let invalid = MagicEventKind::LifeChanged {
        game,
        player: PlayerId(1),
        before: 99.into(),
        after: 18.into(),
    };
    assert!(matches!(
        setup.stage(vec![valid, invalid]),
        Err(SemanticSetupError::InvalidState(_))
    ));
    assert_eq!(setup.engine().serialization_record(), before);
    assert_eq!(setup.stage(Vec::new()), Err(SemanticSetupError::Poisoned));
    assert!(matches!(setup.finish(), Err(SemanticSetupError::Poisoned)));
}

#[test]
fn semantic_setup_enforces_total_event_limit_before_applying_excess() {
    let mut setup = SemanticSetup::new(fresh()).unwrap();
    let event = MagicEventKind::LifeChanged {
        game: setup.engine().state.active_game_id(),
        player: PlayerId(1),
        before: 20.into(),
        after: 20.into(),
    };
    setup.stage(vec![event.clone()]).unwrap();
    let before = setup.engine().serialization_record();
    assert_eq!(
        setup.stage(vec![event; MAX_SEMANTIC_SETUP_EVENTS]),
        Err(SemanticSetupError::Limit)
    );
    assert_eq!(setup.engine().serialization_record(), before);
    assert!(matches!(setup.finish(), Err(SemanticSetupError::Poisoned)));
}

#[path = "semantic_setup_knowledge_tests.rs"]
mod knowledge;

#[path = "semantic_setup_combat_tests.rs"]
mod combat;
#[path = "semantic_setup_effect_tests.rs"]
mod effects;
