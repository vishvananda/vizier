use super::*;

#[test]
fn scenario_card_returned_to_hidden_hand_rebuilds_its_retained_history() {
    rebuild_scenario_history(ZoneKind::Hand, false);
}

#[test]
fn scenario_card_returned_to_visible_hand_keeps_its_identity_and_rights() {
    rebuild_scenario_history(ZoneKind::Hand, true);
}

#[test]
fn scenario_card_returned_to_hidden_library_rebuilds_its_retained_history() {
    rebuild_scenario_history(ZoneKind::Library, false);
}

#[test]
fn scenario_card_returned_to_visible_library_keeps_its_identity_and_rights() {
    rebuild_scenario_history(ZoneKind::Library, true);
}

fn scenario_with_retained_activation() -> (
    MagicEngine,
    CardPack,
    BTreeMap<PlayerId, Vec<CardDefId>>,
    CardDefId,
) {
    let (mut engine, pack, decks, warrior) = opening_permanent_fixture_with("Dwarven Warriors");
    let mut driver = crate::game::test_support::Driver::new();
    for player in [PlayerId(1), PlayerId(2)] {
        driver.commit(&mut engine, player, MagicCommand::KeepOpeningHand);
    }
    // Setup creatures cannot tap on the first player's opening turn. Begin
    // their controller's turn before testing the real activation cost.
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    let source = engine
        .objects_in(engine.location(crate::state::ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(warrior))
        .expect("opening warrior");
    let outcome = driver.submit(
        &mut engine,
        PlayerId(2),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("warrior target offer: {outcome:?}");
    };
    let command = decision
        .choose_single(crate::Target::Object(source))
        .expect("warrior target");
    driver.commit(&mut engine, PlayerId(2), command);
    driver.resolve(&mut engine);
    (engine, pack, decks, warrior)
}

fn rebuild_scenario_history(zone: ZoneKind, reveal: bool) {
    let (mut engine, pack, decks, warrior) = scenario_with_retained_activation();
    move_opening_lion(&mut engine, warrior, zone, 1003);
    if reveal {
        let object = engine
            .objects_in(engine.location(zone, Some(PlayerId(2))))
            .iter()
            .copied()
            .find(|object| engine.card_definition(*object) == Some(warrior))
            .expect("current warrior");
        let spec = if zone == ZoneKind::Library {
            crate::game::knowledge::ObjectKnowledgeSpec::SELECTED_POSITION
        } else {
            crate::game::knowledge::ObjectKnowledgeSpec::REVEALED
        };
        let source = crate::state::RulesSource::Rule(crate::state::RuleTag(104));
        let events = crate::game::knowledge::objects_mutations_with(
            engine.rules_query(),
            &source,
            &[PlayerId(1)],
            &[object],
            &spec,
        )
        .expect("reveal current card");
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1004),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: CommandOrigin::System,
        };
        assert!(matches!(
            engine.commit(meta, source, events),
            MagicOutcome::Committed(_)
        ));
    }
    for viewer in [PlayerId(1), PlayerId(2)] {
        let mut projection = ViewerProjection::for_player_view(viewer, 7);
        let view = player_view(&engine, &mut projection).expect("hand view");
        let graph = view.recipient().graph();
        assert_eq!(
            graph.snapshots.len(),
            1,
            "history retains the departed ability source"
        );
        let card = graph
            .scenario_cards
            .iter()
            .find(|card| card.definition == warrior)
            .expect("scenario card");
        assert_eq!(
            card.handle.is_some(),
            zone == ZoneKind::Hand && (viewer == PlayerId(2) || reveal)
        );
        if viewer == PlayerId(1) && !reveal {
            assert!(
                graph.visible_other_hands.is_empty(),
                "an opponent's hand stays hidden"
            );
        }
        assert_eq!(
            graph.snapshots[0].representation.card_definition(),
            Some(warrior)
        );
        // An untracked hidden copy may occupy either hidden zone in a
        // recipient's worlds. Choose a valid deal in the zone this test
        // exercises, without turning that guess into observed knowledge.
        let hypothesis = (103..=118)
            .map(|seed| {
                sample_root_hypothesis(
                    &pack,
                    graph,
                    view.recipient().knowledge(),
                    view.recipient().rights(),
                    &decks,
                    [seed; 32],
                )
                .expect("deal scenario card with a retained source")
            })
            .find(|hypothesis| {
                let cards = if zone == ZoneKind::Hand {
                    &hypothesis.hands
                } else {
                    &hypothesis.libraries
                };
                cards[&PlayerId(2)].contains(&warrior)
            })
            .expect("sample the hidden zone under test");
        if let Some(slot) = hypothesis.hidden_successors.get(&graph.snapshots[0].handle) {
            assert_eq!(slot.owner, PlayerId(2));
            assert_eq!(slot.zone, zone);
            for invalid_slot in [
                crate::SemanticHiddenCardSlot {
                    zone: ZoneKind::Graveyard,
                    ..*slot
                },
                crate::SemanticHiddenCardSlot {
                    index: u32::MAX,
                    ..*slot
                },
                crate::SemanticHiddenCardSlot {
                    owner: PlayerId(1),
                    ..*slot
                },
            ] {
                let mut invalid = hypothesis.clone();
                invalid
                    .hidden_successors
                    .insert(graph.snapshots[0].handle, invalid_slot);
                assert_eq!(
                    MagicEngine::from_semantic_graph(
                        MatchId([103; 16]),
                        [103; 32],
                        pack.clone(),
                        graph,
                        &invalid
                    )
                    .err(),
                    Some(crate::SimulationError::InvalidObservation)
                );
            }
        }
        let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([103; 16]),
            [103; 32],
            pack.clone(),
            graph,
            &hypothesis,
        )
        .expect("restore scenario card in hand with a retained source");
        let hand = root.objects_in(root.location(zone, Some(PlayerId(2))));
        let warrior_object = hand
            .iter()
            .copied()
            .find(|object| root.card_definition(*object) == Some(warrior))
            .expect("restored warrior");
        assert_eq!(
            root.scenario_presentation_origin(warrior_object),
            Some(card.slot)
        );
        if let Some(handle) = card.handle {
            assert_eq!(bindings[&handle], warrior_object);
        }
        let mut projection = ViewerProjection::for_player_view(viewer, 7);
        let rebuilt = player_view(&root, &mut projection).expect("reexport retained source");
        assert_eq!(rebuilt.recipient().graph().snapshots.len(), 1);
        assert_eq!(
            rebuilt.recipient().graph().rules_history.len(),
            graph.rules_history.len()
        );
        let origin = |cards: &[crate::SemanticScenarioCard]| {
            cards
                .iter()
                .map(|card| {
                    (
                        card.slot,
                        card.owner,
                        card.definition,
                        card.handle.is_some(),
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            origin(&rebuilt.recipient().graph().scenario_cards),
            origin(&graph.scenario_cards)
        );
    }
}
