//! Reuse production graph inputs for related decoder identity counterexamples.
use super::*;

pub(super) fn public_effect_target_fixture() -> (CardPack, proto::ReferenceGraph) {
    static FIXTURE: std::sync::OnceLock<(CardPack, proto::ReferenceGraph)> =
        std::sync::OnceLock::new();
    FIXTURE
        .get_or_init(|| {
            reach(|graph| {
                !graph.effects.is_empty()
                    && graph.stack.iter().any(|entry| {
                        entry
                            .references
                            .target_groups
                            .iter()
                            .flatten()
                            .any(|target| {
                                matches!(
                                    target,
                                    SemanticReferenceTarget::Object(
                                        SemanticObjectReference::Present(_)
                                    )
                                )
                            })
                    })
            })
        })
        .clone()
}

/// The first graph in a random game that `wanted` accepts, as a message the
/// rejections below can damage.
pub(super) fn reach(
    wanted: impl Fn(&SemanticReferenceGraph) -> bool,
) -> (CardPack, proto::ReferenceGraph) {
    let pack = pack();
    for seed in 0..4_u8 {
        let mut engine = game(&pack, seed);
        let mut state = u64::from(seed) * 7919 + 1;
        for index in 0..400 {
            if let Ok(graph) = engine.semantic_reference_graph(PlayerId(1))
                && wanted(&graph)
            {
                let bytes = encode_reference_graph(&graph).expect("encode");
                return (
                    pack,
                    proto::ReferenceGraph::decode(&*bytes).expect("message"),
                );
            }
            if !step(&mut engine, &mut state, 2_000 + index) {
                break;
            }
        }
    }
    panic!("no game reached the wanted graph");
}

// Decoder counterexamples start from immutable graph inputs produced by the
// same seeded game. Each caller gets its own message to mutate; random-game
// round trips still drive every original seed and step independently.
pub(super) fn spell_fixture() -> (CardPack, proto::ReferenceGraph) {
    static FIXTURE: std::sync::OnceLock<(CardPack, proto::ReferenceGraph)> =
        std::sync::OnceLock::new();
    FIXTURE.get_or_init(|| reach(spell)).clone()
}

pub(super) fn battlefield_fixture() -> (CardPack, proto::ReferenceGraph) {
    static FIXTURE: std::sync::OnceLock<(CardPack, proto::ReferenceGraph)> =
        std::sync::OnceLock::new();
    FIXTURE
        .get_or_init(|| reach(|graph| !graph.battlefield.is_empty()))
        .clone()
}

pub(super) fn battlefield_spell_fixture() -> (CardPack, proto::ReferenceGraph) {
    static FIXTURE: std::sync::OnceLock<(CardPack, proto::ReferenceGraph)> =
        std::sync::OnceLock::new();
    FIXTURE
        .get_or_init(|| reach(|graph| spell(graph) && !graph.battlefield.is_empty()))
        .clone()
}

pub(super) fn spell(graph: &SemanticReferenceGraph) -> bool {
    graph.stack.iter().any(|entry| entry.spell.is_some())
}
