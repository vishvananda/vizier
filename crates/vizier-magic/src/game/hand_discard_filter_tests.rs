//! The printed reveal and choice, including both recipients and restored continuations.
use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::game::{MagicOutcome, Target};
use crate::state::{KnowledgeMask, ZoneKind};
use vizier_core::{MatchId, PlayerId};

const SPELL: &str = "00000000-0000-4000-8000-000000009951";
const NONLAND: &str = "00000000-0000-4000-8000-000000009952";
const LAND: &str = "00000000-0000-4000-8000-000000009953";
const TEXT: &str = "Target opponent reveals their hand. You choose a nonland card from it. That player discards that card.";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000009951","name":"Generic Revealed Discard","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"$TEXT"}
{"oracle_id":"00000000-0000-4000-8000-000000009952","name":"Generic Selectable Artifact","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature","power":"1","toughness":"1","oracle_text":""}
{"oracle_id":"00000000-0000-4000-8000-000000009953","name":"Generic Excluded Artifact Land","layout":"normal","type_line":"Artifact Land","oracle_text":"{T}: Add {C}."}"#;

#[test]
fn mass_hand_discard_reveals_the_land_that_stays_in_hand() {
    let a = PlayerId(1);
    let b = PlayerId(2);
    let mut engine = engine_with_card_source_and_opening(
        MatchId([120; 16]),
        &CARDS.replace(
            "$TEXT",
            "Target player reveals their hand and discards all nonland cards.",
        ),
        &[NONLAND, NONLAND, NONLAND, SPELL],
        &[LAND, LAND, NONLAND],
        2,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let spell = object_in(&engine, Some(a), ZoneKind::Hand, SPELL);
    let land = object_in(&engine, Some(b), ZoneKind::Hand, LAND);
    assert!(
        !engine
            .rules_query()
            .object_knowledge(a, land)
            .contains(KnowledgeMask::DEFINITION)
    );
    driver.cast_target(&mut engine, a, spell, Target::Player(b));
    driver.pass_holder(&mut engine);
    driver.pass_holder(&mut engine);
    assert_eq!(
        engine.objects_in(engine.location(ZoneKind::Hand, Some(b))),
        [land]
    );
    assert!(
        engine
            .rules_query()
            .object_knowledge(a, land)
            .contains(KnowledgeMask::DEFINITION)
    );
    object_in(&engine, Some(b), ZoneKind::Graveyard, NONLAND);
    assert_recipient_roots(&engine);
}

pub(super) fn reveal_includes_excluded_lands_and_restores_the_filtered_choice() {
    let a = PlayerId(1);
    let b = PlayerId(2);
    let mut engine = engine_with_card_source_and_opening(
        MatchId([119; 16]),
        &CARDS.replace("$TEXT", TEXT),
        &[NONLAND, NONLAND, NONLAND, SPELL],
        &[LAND, LAND, NONLAND],
        2,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let spell = object_in(&engine, Some(a), ZoneKind::Hand, SPELL);
    let nonland = object_in(&engine, Some(b), ZoneKind::Hand, NONLAND);
    let land = object_in(&engine, Some(b), ZoneKind::Hand, LAND);
    assert!(
        !engine
            .rules_query()
            .object_knowledge(a, land)
            .contains(KnowledgeMask::DEFINITION)
    );
    driver.cast_target(&mut engine, a, spell, Target::Player(b));
    driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedObjectGroup(choice) = driver.pass_holder(&mut engine) else {
        panic!("discard choice");
    };
    assert_eq!(choice.player, a);
    assert_eq!(choice.candidates, [nonland]);
    assert_eq!((choice.minimum, choice.maximum), (1, 1));
    let rejected = driver.submit(
        &mut engine,
        a,
        crate::MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: vec![land],
        },
        String::new(),
    );
    assert_eq!(
        rejected,
        MagicOutcome::Rejected(crate::CommandRejection::IllegalObjectDecision)
    );
    for viewer in [a, b] {
        for card in [land, nonland] {
            assert!(
                engine
                    .rules_query()
                    .object_knowledge(viewer, card)
                    .contains(KnowledgeMask::DEFINITION)
            );
        }
    }
    assert_recipient_roots(&engine);
    let command = choice.choose(vec![nonland]).unwrap();
    engine
        .player_view_action_for_command(
            &mut crate::ViewerProjection::for_player_view(a, 7),
            a,
            &command,
        )
        .expect("issued hand choice binds");
    driver.checkpoint(&engine);
    driver.commit(&mut engine, a, command);
    assert!(engine.stack_objects().is_empty());
    assert_eq!(
        engine.objects_in(engine.location(ZoneKind::Hand, Some(b))),
        [land]
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(b)))
            .len(),
        1
    );
    assert_recipient_roots(&engine);
}

fn assert_recipient_roots(engine: &crate::MagicEngine) {
    use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    for viewer in [PlayerId(1), PlayerId(2)] {
        let cursor = ObservationCursor::new(
            StreamScope {
                session: engine.match_id().0,
                recipient: viewer,
                rules: engine.card_pack().ruleset().hash(),
                content: engine.card_pack().canonical_hash(),
                schema: CURSOR_SCHEMA,
            },
            Position {
                sequence: 0,
                digest: vizier_core::Hash256::ZERO,
            },
        )
        .unwrap();
        let view = engine
            .player_view(
                &mut crate::ViewerProjection::for_player_view(viewer, 7),
                cursor,
                |player, kind| {
                    Some(crate::SemanticLocation {
                        region: crate::SemanticRegionHandle(
                            u64::from(player.0) * 10 + kind as u64 + 1,
                        ),
                        container: None,
                    })
                },
            )
            .unwrap();
        let graph = view.recipient().graph();
        let hypothesis = crate::game::test_support::recipient_truth(engine, graph);
        let result = crate::MagicEngine::from_semantic_graph(
            MatchId([120; 16]),
            [120; 32],
            engine.card_pack().clone(),
            graph,
            &hypothesis,
        );
        if graph.pending
            && graph
                .decision_control
                .is_some_and(|control| control.authority != viewer)
        {
            assert!(matches!(
                result,
                Err(crate::SimulationError::IncompleteKnowledge)
            ));
        } else {
            result.expect("independent recipient root");
        }
    }
}

pub(super) fn surveil_tail_uses_the_committed_discard_and_restores_its_root() {
    let a = PlayerId(1);
    let b = PlayerId(2);
    let text = format!("{TEXT}\\nSurveil 1.");
    let mut engine = engine_with_card_source_and_opening(
        MatchId([123; 16]),
        &CARDS.replace("$TEXT", &text),
        &[NONLAND, NONLAND, NONLAND, SPELL],
        &[LAND, LAND, NONLAND],
        2,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let spell = object_in(&engine, Some(a), ZoneKind::Hand, SPELL);
    driver.cast_target(&mut engine, a, spell, Target::Player(b));
    driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedObjectGroup(discard) = driver.pass_holder(&mut engine) else {
        panic!("discard choice")
    };
    let MagicOutcome::SuspendedObjectGroup(surveil) = driver.submit(
        &mut engine,
        a,
        discard.choose(discard.candidates.clone()).unwrap(),
        String::new(),
    ) else {
        panic!("surveil choice")
    };
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(b)))
            .len(),
        1
    );
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        a,
        surveil.choose(surveil.candidates.clone()).unwrap(),
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(b)))
            .len(),
        1
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(a)))
            .len(),
        2
    );
    assert!(engine.stack_objects().is_empty());
}

pub(super) fn amass_tail_creates_an_army_after_the_discard() {
    let a = PlayerId(1);
    let b = PlayerId(2);
    let text = format!("{TEXT}\\nAmass Orcs 2.");
    let mut engine = engine_with_card_source_and_opening(
        MatchId([124; 16]),
        &CARDS.replace("$TEXT", &text),
        &[NONLAND, NONLAND, NONLAND, SPELL],
        &[LAND, LAND, NONLAND],
        2,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let spell = object_in(&engine, Some(a), ZoneKind::Hand, SPELL);
    driver.cast_target(&mut engine, a, spell, Target::Player(b));
    driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedObjectGroup(discard) = driver.pass_holder(&mut engine) else {
        panic!("discard choice")
    };
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        a,
        discard.choose(discard.candidates.clone()).unwrap(),
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(b)))
            .len(),
        1
    );
    let [army] = engine.objects_in(engine.location(ZoneKind::Battlefield, None)) else {
        panic!("one army")
    };
    let current = engine.current_characteristics(*army).unwrap();
    assert_eq!(current.power.unwrap().get(), 2);
    assert_eq!(current.toughness.unwrap().get(), 2);
    assert!(engine.stack_objects().is_empty());
    assert_recipient_roots(&engine);
}

#[test]
fn positive_spell_filter_keeps_types_and_chooser_distinct() {
    use crate::game::{evaluator::HandDiscardFilter, hand_discard_filter};
    use std::collections::BTreeSet;
    use vizier_rules::RevealedHandSpellTypes;

    const INSTANT: &str = "4457ed35-7c10-48c8-9776-456485fdf070"; // Lightning Bolt
    const SORCERY: &str = "2837888c-bfa8-4955-9334-0605ad409f7e"; // Lava Spike
    const KINDRED_INSTANT: &str = "f07b821c-bbc1-4def-b009-6c03689478d0"; // Tarfire
    const ARTIFACT: &str = "17dbbca3-ac1c-4d4e-9618-3e66ac3ccd24"; // Urza's Bauble
    const CREATURE: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0"; // Grizzly Bears
    const LAND: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685"; // Mountain
    let a = PlayerId(1);
    let b = PlayerId(2);
    let engine = crate::game::test_support::engine_with_cardpack_and_opening(
        MatchId([121; 16]),
        crate::game::test_support::supported_playtest_pack(),
        &[INSTANT, CREATURE, CREATURE, CREATURE, CREATURE, CREATURE],
        &[INSTANT, SORCERY, KINDRED_INSTANT, ARTIFACT, CREATURE, LAND],
        6,
    );
    let expected: BTreeSet<_> = [INSTANT, SORCERY, KINDRED_INSTANT]
        .into_iter()
        .map(|id| object_in(&engine, Some(b), ZoneKind::Hand, id))
        .collect();
    let candidates = hand_discard_filter::candidates(
        &engine,
        b,
        HandDiscardFilter::SpellTypes(RevealedHandSpellTypes::InstantOrSorcery),
    )
    .unwrap();
    assert_eq!(candidates.into_iter().collect::<BTreeSet<_>>(), expected);
    let instant: BTreeSet<_> = hand_discard_filter::candidates(
        &engine,
        b,
        HandDiscardFilter::SpellTypes(RevealedHandSpellTypes::Instant),
    )
    .unwrap()
    .into_iter()
    .collect();
    assert_eq!(
        instant,
        [INSTANT, KINDRED_INSTANT]
            .into_iter()
            .map(|id| object_in(&engine, Some(b), ZoneKind::Hand, id))
            .collect()
    );
    let sorcery = hand_discard_filter::candidates(
        &engine,
        b,
        HandDiscardFilter::SpellTypes(RevealedHandSpellTypes::Sorcery),
    )
    .unwrap();
    assert_eq!(
        sorcery,
        [object_in(&engine, Some(b), ZoneKind::Hand, SORCERY)]
    );
    assert!(
        hand_discard_filter::candidates(&engine, b, HandDiscardFilter::ExcludedTypes(u8::MAX))
            .is_err()
    );
    assert_eq!(
        hand_discard_filter::candidates(
            &engine,
            a,
            HandDiscardFilter::SpellTypes(RevealedHandSpellTypes::Sorcery)
        )
        .unwrap(),
        []
    );
}
