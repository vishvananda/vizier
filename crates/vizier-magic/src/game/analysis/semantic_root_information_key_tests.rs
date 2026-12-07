use super::*;

#[test]
fn native_roots_share_an_information_key_only_with_the_same_view() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let deck = |cards: &[&str]| {
        cards
            .iter()
            .map(|oracle| pack.id_for_oracle(oracle).expect("card"))
            .collect::<Vec<_>>()
    };
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([71; 16]),
        [72; 32],
        pack.clone(),
        [
            (PlayerId(1), deck(RED_GREEN)),
            (PlayerId(2), deck(WHITE_GREEN)),
        ],
        7,
    )
    .expect("engine");
    let viewer = PlayerId(1);
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let hypothesis = truth(&engine, &graph);
    let key = |hypothesis: &SemanticRootHypothesis, seed: u8| {
        let root = MagicEngine::from_semantic_graph(
            MatchId([seed; 16]),
            [seed; 32],
            pack.clone(),
            &graph,
            hypothesis,
        )
        .unwrap_or_else(|error| panic!("root seed {seed}: {error:?}"));
        HypotheticalPosition::new(root, u64::from(seed), BTreeMap::new()).information_key(viewer)
    };
    // The opponent's hidden cards may differ; the recipient's view does not.
    let mut shuffled = hypothesis.clone();
    shuffled
        .libraries
        .get_mut(&PlayerId(2))
        .expect("library")
        .reverse();
    assert_eq!(key(&hypothesis, 1), key(&shuffled, 2));
    // A visible hand cannot be changed merely by changing the hidden-world
    // hypothesis: the graph binds each of its card definitions and handles.
    let mut swapped = hypothesis.clone();
    let hand = swapped.hands.get_mut(&viewer).expect("hand");
    let library = swapped.libraries.get_mut(&viewer).expect("library");
    let other = library
        .iter()
        .position(|card| !hand.contains(card))
        .expect("a card not in hand");
    std::mem::swap(&mut hand[0], &mut library[other]);
    assert!(MagicEngine::from_semantic_graph(
        MatchId([3; 16]),
        [3; 32],
        pack.clone(),
        &graph,
        &swapped,
    )
    .is_err());
    // A different recipient hand comes from a different graph and key.
    let different = MagicEngine::new_with_opening_hands(
        MatchId([73; 16]),
        [73; 32],
        pack.clone(),
        [
            (
                PlayerId(1),
                vec![pack.id_for_oracle(PLAINS).expect("Plains"); 20],
            ),
            (PlayerId(2), deck(WHITE_GREEN)),
        ],
        7,
    )
    .expect("different visible hand");
    let different_graph = different
        .semantic_reference_graph(viewer)
        .expect("different graph");
    let different_root = MagicEngine::from_semantic_graph(
        MatchId([74; 16]),
        [74; 32],
        pack.clone(),
        &different_graph,
        &truth(&different, &different_graph),
    )
    .expect("different root");
    assert_ne!(
        key(&hypothesis, 1),
        HypotheticalPosition::new(different_root, 74, BTreeMap::new()).information_key(viewer)
    );
}
