//! Exact exile incarnations survive neither departure nor re-exile.
use crate::game::test_support::Driver;
use crate::state::{MagicEventKind, ObjectRole, RegionPlacement, ZoneChangeRequest, ZoneKind};
use crate::{AbilityActivation, CardPack, PuzzleCard, PuzzleSetup, Target};
use crate::{MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};

#[test]
fn imprint_does_not_follow_an_exiled_card_into_a_new_incarnation() {
    super::super::champion::assert_support();
    let cards = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006073","name":"Generic Linked Host","layout":"normal","type_line":"Artifact Creature","power":"1","toughness":"4","oracle_text":"{0}: Exile target artifact card from a graveyard.\nThis creature has all activated abilities of all cards exiled with it."}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006074","name":"Generic Linked Donor","layout":"normal","type_line":"Artifact","oracle_text":"{0}: You gain 3 life."}"#,
    );
    let pack = CardPack::from_json_lines(cards).unwrap();
    let definitions = pack
        .catalog()
        .cards
        .iter()
        .map(|card| card.id)
        .collect::<Vec<_>>();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([73; 16]),
        [74; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: definitions
                .iter()
                .zip([ZoneKind::Battlefield, ZoneKind::Graveyard])
                .map(|(definition, zone)| PuzzleCard {
                    definition: *definition,
                    owner: PlayerId(1),
                    zone,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .unwrap();
    let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let donor = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))[0];
    let mut driver = Driver::new();
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        "imprint".to_owned(),
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("{outcome:?}")
    };
    driver.commit(
        &mut engine,
        PlayerId(1),
        decision.choose_single(Target::Object(donor)).unwrap(),
    );
    driver.pass_window(&mut engine);
    assert_eq!(
        engine
            .current_characteristics(source)
            .unwrap()
            .abilities
            .len(),
        3
    );
    let exiled = engine.objects_in(engine.location(ZoneKind::Exile, None))[0];
    let departed = move_card(&mut engine, exiled, ZoneKind::Graveyard);
    assert_eq!(
        engine
            .current_characteristics(source)
            .unwrap()
            .abilities
            .len(),
        2
    );
    assert_roots(&engine);
    let returned = move_card(&mut engine, departed, ZoneKind::Exile);
    assert_ne!(returned, exiled);
    assert_eq!(
        engine
            .current_characteristics(source)
            .unwrap()
            .abilities
            .len(),
        2
    );
    assert_roots(&engine);
}

fn move_card(engine: &mut MagicEngine, object: ObjectId, zone: ZoneKind) -> ObjectId {
    let location = engine.location(zone, (zone == ZoneKind::Graveyard).then_some(PlayerId(1)));
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            object,
            engine.state.root_game,
            location,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let next = batch.transitions[0].successors[0].object.id;
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(engine.state.next_event.0 + 1000),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        crate::state::RulesSource::Object(crate::state::ObjectReference::Live(object)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    next
}

fn assert_roots(engine: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        assert!(graph.effects.is_empty());
        let root = MagicEngine::from_semantic_graph(
            MatchId([75; 16]),
            [75; 32],
            engine.card_pack().clone(),
            &graph,
            &crate::game::test_support::recipient_truth(engine, &graph),
        )
        .unwrap();
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
    }
}
