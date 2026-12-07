use super::*;

#[test]
fn simulation_live_root_translates_and_fences_production_commands() {
    let mut live = engine(false);
    let root = live.simulation_root(PlayerId(1)).unwrap();
    let hypothetical = position(&live);
    assert_eq!(
        root.observation(),
        &live.observe_for_simulation(PlayerId(1)).unwrap()
    );
    let play = hypothetical
        .legal_actions(64)
        .unwrap()
        .actions
        .into_iter()
        .find(|action| matches!(action.kind, SimulationActionKind::PlayLand(_)))
        .unwrap();
    let command = root.command(&live, &play).unwrap();
    let meta = MagicCommandMeta {
        match_id: live.match_id(),
        command_id: ClientCommandId(93),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: live.state.revision,
        origin: CommandOrigin::Player,
    };
    assert!(matches!(
        live.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        root.command(&live, &play),
        Err(SimulationError::InvalidAction)
    ));
}

#[test]
fn simulation_live_root_rejects_foreign_actor_match_and_forged_handle() {
    let live = engine(false);
    assert!(matches!(
        live.simulation_root(PlayerId(2)),
        Err(SimulationError::InvalidAction)
    ));
    let root = live.simulation_root(PlayerId(1)).unwrap();
    let pass = SimulationAction {
        player: PlayerId(1),
        kind: SimulationActionKind::Pass,
    };
    assert!(root.command(&live, &pass).is_ok());
    assert!(matches!(
        root.command(&engine(true), &pass),
        Err(SimulationError::InvalidAction)
    ));
    for action in [
        SimulationAction {
            player: PlayerId(2),
            kind: SimulationActionKind::Pass,
        },
        SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::PlayLand(AnalysisHandle(u64::MAX)),
        },
        SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::Block(Vec::new()),
        },
    ] {
        assert!(matches!(
            root.command(&live, &action),
            Err(SimulationError::InvalidAction)
        ));
    }
}

#[test]
fn simulation_live_root_rejects_uncommitted_decision_change() {
    let mut live = engine(false);
    let cards = live
        .objects_in(live.location(ZoneKind::Hand, Some(PlayerId(1))))
        .to_vec();
    let bears = live.pack.id_for_oracle(BEARS).unwrap();
    let spell = *cards
        .iter()
        .find(|card| live.card_definition(**card) == Some(bears))
        .unwrap();
    for card in cards.into_iter().filter(|card| *card != spell) {
        move_card(&mut live, card, ZoneKind::Battlefield);
    }
    let root = live.simulation_root(PlayerId(1)).unwrap();
    let revision = live.state.revision;
    let meta = MagicCommandMeta {
        match_id: live.match_id(),
        command_id: ClientCommandId(93),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: revision,
        origin: CommandOrigin::Player,
    };
    let outcome = live.submit(meta, MagicCommand::CastSpell { object: spell });
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    assert_eq!(live.state.revision, revision);
    assert!(matches!(
        root.command(
            &live,
            &SimulationAction {
                player: PlayerId(1),
                kind: SimulationActionKind::Pass,
            }
        ),
        Err(SimulationError::InvalidAction)
    ));
}

#[test]
fn simulation_live_root_rejects_divergent_same_revision_engine() {
    let live = engine(false);
    let root = live.simulation_root(PlayerId(1)).unwrap();
    let mut divergent = live.clone();
    let region = divergent.location(ZoneKind::Hand, Some(PlayerId(1))).region;
    let game = divergent.state.active_game_id();
    let region = divergent
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .regions
        .get_mut(region)
        .unwrap();
    region.loose_objects.swap(0, 2);
    assert_eq!(live.match_id(), divergent.match_id());
    assert_eq!(live.state.revision, divergent.state.revision);
    let action = SimulationAction {
        player: PlayerId(1),
        kind: SimulationActionKind::Pass,
    };
    assert!(matches!(
        root.command(&divergent, &action),
        Err(SimulationError::InvalidAction)
    ));
}

#[test]
fn simulation_live_root_rejects_changed_pack_even_with_identical_state() {
    let live = engine(false);
    let root = live.simulation_root(PlayerId(1)).unwrap();
    let mut changed = live.clone();
    changed.pack =
        CardPack::from_json_lines(&CARDS.replace("Grizzly Bears", "Different Bears")).unwrap();
    assert_eq!(live.state.canonical_hash(), changed.state.canonical_hash());
    assert_ne!(live.pack.canonical_hash(), changed.pack.canonical_hash());
    let action = SimulationAction {
        player: PlayerId(1),
        kind: SimulationActionKind::Pass,
    };
    assert!(matches!(
        root.command(&changed, &action),
        Err(SimulationError::InvalidAction)
    ));
}
