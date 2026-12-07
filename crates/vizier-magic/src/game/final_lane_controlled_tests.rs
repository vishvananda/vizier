//! Controlled spell choices use the issuing recipient and durable observations.
use super::*;

#[track_caller]
fn observe(
    engine: &MagicEngine,
    source: &mut crate::RecipientKnowledgePublisher,
    projections: &mut [crate::ViewerProjection; 2],
) -> [crate::PlayerView; 2] {
    source.capture_to(engine).unwrap_or_else(|error| {
        panic!(
            "capture controlled-play revision {:?}: {error:?}",
            engine.state.revision
        )
    });
    std::array::from_fn(|index| {
        let viewer = PlayerId(u32::try_from(index).unwrap() + 1);
        let memory = source.knowledge(viewer).unwrap();
        engine
            .player_view(
                &mut projections[index],
                *memory.cursor(),
                crate::RecipientKnowledgePublisher::location,
            )
            .expect("complete current controlled-play view")
            .with_recipient_knowledge(memory.clone())
            .expect("publisher covers current observations")
    })
}

fn assert_inspection(views: &[crate::PlayerView; 2]) {
    let choice = views[0]
        .recipient()
        .graph()
        .pending_object_choice
        .as_ref()
        .unwrap();
    assert_eq!(choice.ordered_inspection.len(), 3);
    assert_eq!(choice.inspected.len(), 3);
    let library = views[0]
        .view()
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
        .unwrap();
    assert_eq!(library.count, 4);
    assert_eq!(library.cards.len(), 3);
    assert!(
        library
            .cards
            .iter()
            .rev()
            .map(|card| card.handle)
            .eq(choice.ordered_inspection.iter().map(|handle| handle.0))
    );
    assert_eq!(
        choice
            .inspected
            .iter()
            .map(|card| card.definition)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        3
    );
    assert!(views[1].recipient().graph().pending_object_choice.is_none());
    assert!(views[1].recipient().graph().visible_library.is_empty());
    assert_eq!(views[0].decision_scope().unwrap().subject, PlayerId(2));
    assert_eq!(views[0].decision_scope().unwrap().authority, PlayerId(1));
}

fn choose_from_view(
    engine: &mut MagicEngine,
    projection: &mut crate::ViewerProjection,
    view: &crate::PlayerView,
    object: ObjectId,
    driver: &Driver,
) -> MagicOutcome {
    let choice = view
        .recipient()
        .graph()
        .pending_object_choice
        .as_ref()
        .unwrap();
    let handle = choice
        .candidates
        .iter()
        .copied()
        .find(|handle| projection.resolve(handle.0) == Some(object))
        .unwrap();
    let action = crate::SimulationAction {
        player: view.decision_scope().unwrap().authority,
        kind: crate::SimulationActionKind::ChooseObject(handle),
    };
    let (meta, command) = engine
        .player_view_dispatch(
            projection,
            &action,
            ActorId(101),
            driver.meta(engine, PlayerId(2)).command_id,
        )
        .expect("controller dispatches issued subject choice");
    assert_eq!(meta.player, view.decision_scope().unwrap().subject);
    engine.submit(meta, command)
}

fn object_choice_after(
    engine: &MagicEngine,
    outcome: MagicOutcome,
) -> crate::PendingObjectChoiceDecision {
    match outcome {
        MagicOutcome::SuspendedObjectChoice(choice) => choice,
        MagicOutcome::Committed(_) => engine
            .pending_object_choice_decision()
            .expect("object choice at the committed boundary"),
        other => panic!("object choice: {other:?}"),
    }
}

fn controlled_fixture(second: &[&str]) -> MagicEngine {
    let mut first_deck = vec![FOREST, MOUNTAIN, BEARS, BOLT];
    first_deck.extend([WORD_OF_COMMAND; 6]);
    let mut second_deck = vec![FOREST, MOUNTAIN, BEARS, BOLT];
    second_deck.extend_from_slice(second);
    let mut engine = engine_with_cardpack_and_opening(
        MatchId(*b"word-command-001"),
        supported_playtest_pack(),
        &first_deck,
        &second_deck,
        6,
    );
    for player in engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap()
        .players
        .values_mut()
    {
        player.unlimited_mana = true;
    }
    engine.initial_state = crate::game::share_state(engine.state.clone());
    engine
}

#[test]
fn word_of_command_reuses_cast_choices_and_controls_only_that_resolution() {
    let second = [NATURAL_SELECTION, BEARS, BEARS, BEARS, BEARS, BEARS];
    let mut engine = controlled_fixture(&second);
    let mut driver = Driver::new();
    let mut source = crate::RecipientKnowledgePublisher::new(&engine).unwrap();
    let mut projections = [
        crate::ViewerProjection::for_player_view(PlayerId(1), 7),
        crate::ViewerProjection::for_player_view(PlayerId(2), 8),
    ];
    observe(&engine, &mut source, &mut projections);
    let word = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, WORD_OF_COMMAND);
    let MagicOutcome::Suspended(targets) = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: word },
        "CastWord".to_owned(),
    ) else {
        panic!("Word target choice");
    };
    driver.commit(
        &mut engine,
        PlayerId(1),
        targets
            .choose_single(Target::Player(PlayerId(2)))
            .expect("opponent target"),
    );
    driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
    let decision = suspended_object(pass_once(&mut engine, &mut driver, PlayerId(2)));
    assert_eq!(
        (decision.player, decision.authority),
        (PlayerId(2), PlayerId(1))
    );
    let views = observe(&engine, &mut source, &mut projections);
    assert_eq!(views[0].decision_scope().unwrap().authority, PlayerId(1));
    assert!(views[1].recipient().graph().pending_object_choice.is_none());
    let controller_view = engine.project(PlayerId(1));
    let controlled_hand = &controller_view
        .players
        .iter()
        .find(|player| player.id == PlayerId(2))
        .expect("target player")
        .hand;
    assert_eq!(controlled_hand.len(), second.len());
    let natural = object_in(
        &engine,
        Some(PlayerId(2)),
        ZoneKind::Hand,
        NATURAL_SELECTION,
    );
    let outcome = choose_from_view(
        &mut engine,
        &mut projections[0],
        &views[0],
        natural,
        &driver,
    );
    let MagicOutcome::Suspended(targets) = outcome else {
        panic!("instructed target choice: {outcome:?}");
    };
    assert_eq!(
        (targets.player, targets.authority),
        (PlayerId(2), PlayerId(1))
    );
    observe(&engine, &mut source, &mut projections);
    driver.commit(
        &mut engine,
        PlayerId(2),
        targets
            .choose_single(Target::Player(PlayerId(2)))
            .expect("Natural Selection target"),
    );
    assert_eq!(
        engine.decision_authority_for(PlayerId(2)),
        Some(PlayerId(2))
    );

    driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
    let outcome = pass_once(&mut engine, &mut driver, PlayerId(2));
    let mut choice = object_choice_after(&engine, outcome);
    assert_eq!(
        (choice.player, choice.authority),
        (PlayerId(2), PlayerId(1))
    );
    let views = observe(&engine, &mut source, &mut projections);
    assert_inspection(&views);
    let first = choice.candidates[0];
    let outcome = choose_from_view(&mut engine, &mut projections[0], &views[0], first, &driver);
    choice = object_choice_after(&engine, outcome);
    let views = observe(&engine, &mut source, &mut projections);
    assert_inspection(&views);
    let second = choice.candidates[0];
    let outcome = choose_from_view(&mut engine, &mut projections[0], &views[0], second, &driver);
    choice = object_choice_after(&engine, outcome);
    observe(&engine, &mut source, &mut projections);
    driver.commit(&mut engine, PlayerId(2), choice.cancel());
    observe(&engine, &mut source, &mut projections);
    crate::RecipientKnowledgePublisher::restore(&engine, source.folds().cloned()).unwrap();
    assert_eq!(
        engine.decision_authority_for(PlayerId(2)),
        Some(PlayerId(2))
    );
}
