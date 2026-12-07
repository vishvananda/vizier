//! Retained event-time knowledge conditions independent recipient worlds.
use super::*;
use std::collections::BTreeSet;

#[test]
fn remembered_library_after_hidden_draw_samples_and_reexports_the_same_view() {
    let mut game = engine(&["9971", "9972", "9971", "9972"], 0);
    let decks = BTreeMap::from([
        (PlayerId(1), truth(&game)),
        (PlayerId(2), vec![definition(&game, "9971"); 4]),
    ]);
    let mut source = RecipientKnowledgePublisher::new(&game).unwrap();
    let objects = game.objects_in(game.location(ZoneKind::Library, Some(PlayerId(1))));
    let grants = objects
        .iter()
        .enumerate()
        .map(|(index, object)| ObjectKnowledgeGrant {
            id: KnowledgeGrantId(index as u64 + 100),
            game: game.state.active_game_id(),
            object: *object,
            facts: KnowledgeMask::ALL,
            source: RulesSource::Rule(RuleTag(504)),
            created_at: game.state.next_timestamp,
            duration: Duration::Permanent,
        })
        .collect();
    let reveal = MagicEventKind::ObjectKnowledgeGranted {
        observation: None,
        game: game.state.active_game_id(),
        viewer: PlayerId(2),
        grants,
    };
    commit(&mut game, reveal);
    source.capture_to(&game).unwrap();
    let shuffled = crate::game::shuffle::library_event(&game.state, PlayerId(1)).unwrap();
    commit(&mut game, shuffled);
    source.capture_to(&game).unwrap();
    draw(&mut game);
    source.capture_to(&game).unwrap();
    let memory = remembered(&source);
    let library = memory.library(PlayerId(1)).unwrap();
    assert_eq!(library.record().count, 3);
    assert_eq!(library.record().withdrawn, 1);
    assert_eq!(library.record().minimum.values().sum::<u32>(), 4);
    let view = game
        .recipient_checkpoint(
            PlayerId(2),
            *memory.cursor(),
            RecipientKnowledgePublisher::location,
        )
        .unwrap()
        .with_knowledge(memory.clone())
        .unwrap();
    let graph = view.graph();
    let constraints =
        crate::recipient_card_constraints(graph, view.knowledge(), view.rights()).unwrap();
    assert_eq!(
        constraints.library[&PlayerId(1)],
        BTreeMap::from([
            (definition(&game, "9971"), 1),
            (definition(&game, "9972"), 1),
        ])
    );
    let mut sampled = BTreeSet::new();
    let rng = game.state.rng;
    for seed in 0_u8..32 {
        let hypothesis = crate::sample_root_hypothesis(
            game.card_pack(),
            graph,
            view.knowledge(),
            view.rights(),
            &decks,
            [seed; 32],
        )
        .unwrap();
        assert!(library.permits_order(&hypothesis.libraries[&PlayerId(1)]));
        sampled.insert(hypothesis.hands[&PlayerId(1)][0]);
        let root = MagicEngine::from_semantic_graph(
            MatchId([231; 16]),
            [seed; 32],
            game.card_pack().clone(),
            graph,
            &hypothesis,
        )
        .unwrap();
        assert_eq!(root.semantic_reference_graph(PlayerId(2)).unwrap(), *graph);
    }
    assert_eq!(sampled, decks[&PlayerId(1)].iter().copied().collect());
    assert_eq!(game.state.rng, rng);
}
