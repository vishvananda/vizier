//! The floor and the sum. Play strength is measured by the arena.

use vizier_core::{MatchId, PlayerId};

use super::ResidualEvaluator;
use crate::bot_search::features::TOKEN_SLOTS;
use crate::bot_search::{
    LinearEvaluator, LinearModel, MaterialEvaluator, SCORE_PER_LOGIT, SearchEvaluator,
    SearchPosition,
};
use crate::{CardPack, MagicEngine, SimulationEvaluationObservation};

/// One ordinary opening position, which is all these claims need: they are
/// about arithmetic, and the arithmetic does not know what it is looking at.
fn position() -> (CardPack, SimulationEvaluationObservation, PlayerId) {
    let pack = crate::bench_boards::pack();
    let id = |name: &str| pack.id_for_name(name).expect("card");
    let green = [vec![id("Forest"); 20], vec![id("Grizzly Bears"); 20]].concat();
    let white = [vec![id("Plains"); 20], vec![id("Savannah Lions"); 20]].concat();
    let live = MagicEngine::new_with_opening_hands(
        MatchId([7; 16]),
        [3; 32],
        pack.clone(),
        [(PlayerId(1), green), (PlayerId(2), white)],
        7,
    )
    .expect("engine");
    let actor = live.semantic_actor();
    let root = live.omniscient_search_root();
    let observation = SearchPosition::observe(&root, actor);
    (pack, observation, actor)
}

/// The property the type exists for. An unfitted residual is the
/// hand-written theory exactly, so a fit starts from its strength rather
/// than from zero and can only be asked for what it is missing.
#[test]
fn an_unfitted_residual_is_the_material_evaluator() {
    let (pack, observation, actor) = position();
    let theory = MaterialEvaluator::new(pack.clone());
    let residual = ResidualEvaluator::unfitted(pack);
    assert_eq!(
        residual.evaluate(&observation, actor),
        theory.evaluate(&observation, actor)
    );
}

/// A correction of some slot this position occupies, for the scale tests.
fn correction(pack: &CardPack) -> LinearEvaluator {
    let mut weights = vec![0_i32; TOKEN_SLOTS];
    for weight in weights.iter_mut().take(TOKEN_SLOTS) {
        *weight = 3;
    }
    let model = LinearModel::from_weights(weights).expect("table length");
    LinearEvaluator::new(pack.clone(), model)
}

/// The value is the sum of its two halves, which is what makes the learned
/// part a correction and not a replacement.
#[test]
fn the_value_is_the_theory_plus_the_correction() {
    let (pack, observation, actor) = position();
    let alone = correction(&pack).evaluate(&observation, actor).value();
    let base = MaterialEvaluator::new(pack.clone())
        .evaluate(&observation, actor)
        .value();
    let residual = ResidualEvaluator::new(
        MaterialEvaluator::new(pack.clone()),
        correction(&pack),
        SCORE_PER_LOGIT,
    );
    assert_ne!(alone, 0, "the correction has to say something to be summed");
    assert_eq!(residual.evaluate(&observation, actor).value(), base + alone);
}

/// The scale is the whole of whether a residual is one. At the linear
/// model's own units a correction dwarfs the theory; at the link's units it
/// adjusts it, and the first fitted correction outweighed its base
/// twenty-nine to one before this was a parameter.
#[test]
fn the_correction_is_weighed_in_the_theorys_units() {
    let (pack, observation, actor) = position();
    let base = MaterialEvaluator::new(pack.clone())
        .evaluate(&observation, actor)
        .value();
    let unscaled = ResidualEvaluator::new(
        MaterialEvaluator::new(pack.clone()),
        correction(&pack),
        SCORE_PER_LOGIT,
    )
    .evaluate(&observation, actor)
    .value();
    // A link of scale 2.1369 over a thousand score units, which is the one
    // the captured corpus fitted.
    let scaled =
        ResidualEvaluator::new(MaterialEvaluator::new(pack.clone()), correction(&pack), 468)
            .evaluate(&observation, actor)
            .value();
    let far = (unscaled - base).abs();
    let near = (scaled - base).abs();
    assert!(far > near * 100, "{far} against {near}");
    assert!(near > 0, "the correction still says something");
}
