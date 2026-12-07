//! What a composition summary is allowed to do to a leaf value.

use vizier_content_magic::CardDefId;

use super::{COMPOSITION_BUCKETS, CompositionSummary, Evidence};
use crate::CardPack;
use crate::bot_search::SearchPosition;
use crate::bot_search::features::{Encoder, Family, TokenKey, TokenSink};

fn pack() -> CardPack {
    crate::bench_boards::pack()
}

/// One ordinary opening position to encode.
fn position(
    pack: &CardPack,
) -> (
    crate::SimulationEvaluationObservation,
    vizier_core::PlayerId,
) {
    use vizier_core::{MatchId, PlayerId};
    let id = |name: &str| pack.id_for_name(name).expect("card");
    let green = [vec![id("Forest"); 20], vec![id("Grizzly Bears"); 20]].concat();
    let white = [vec![id("Plains"); 20], vec![id("Savannah Lions"); 20]].concat();
    let live = crate::MagicEngine::new_with_opening_hands(
        MatchId([11; 16]),
        [4; 32],
        pack.clone(),
        [(PlayerId(1), green), (PlayerId(2), white)],
        7,
    )
    .expect("engine");
    let actor = live.semantic_actor();
    let root = live.omniscient_search_root();
    (SearchPosition::observe(&root, actor), actor)
}

fn deck(pack: &CardPack, names: &[(&str, usize)]) -> Vec<CardDefId> {
    let mut cards = Vec::new();
    for (name, count) in names {
        let id = pack.id_for_name(name).expect("card");
        cards.extend(std::iter::repeat_n(id, *count));
    }
    cards
}

/// An undisclosed deck is not an unknown one. Legality bounds it, so with
/// nothing seen the shape is the pool's own, and the evidence level says how
/// little that rests on.
#[test]
fn an_undisclosed_deck_starts_from_the_legal_pool() {
    let pack = pack();
    let pool = CompositionSummary::of_pool(&pack);
    assert_eq!(pool.evidence(), Evidence::Pool);
    assert!(pool.bucket() < COMPOSITION_BUCKETS);
    // Nothing seen keeps the prior rather than inventing a shape.
    assert_eq!(
        CompositionSummary::of_seen(&pack, &[], pool).bucket(),
        pool.bucket()
    );
    // A list with no spells in it says nothing about a deck's character, so
    // it falls back on the prior rather than reading as a shape of its own.
    let lands = deck(&pack, &[("Forest", 40)]);
    assert_eq!(
        CompositionSummary::of_seen(&pack, &lands, pool).evidence(),
        Evidence::Pool
    );
}

/// Every card seen sharpens the estimate, and the summary says how far it
/// has been sharpened.
#[test]
fn cards_seen_move_the_shape_and_raise_the_evidence() {
    let pack = pack();
    let pool = CompositionSummary::of_pool(&pack);
    let burn = deck(&pack, &[("Lightning Bolt", 3)]);
    let few = CompositionSummary::of_seen(&pack, &burn, pool);
    assert_eq!(few.evidence(), Evidence::Few);

    let more = deck(&pack, &[("Lightning Bolt", 12)]);
    let many = CompositionSummary::of_seen(&pack, &more, pool);
    assert_eq!(many.evidence(), Evidence::Many);
    // The same deck seen further is the same shape held more firmly, and the
    // two are different buckets, because how firmly is part of what the
    // model is told.
    assert_ne!(few.bucket(), many.bucket());

    // A disclosed list is the firmest of all.
    let disclosed = CompositionSummary::of_deck(&pack, &more);
    assert_eq!(disclosed.evidence(), Evidence::Disclosed);
    assert_ne!(disclosed.bucket(), many.bucket());

    // Seeing creatures rather than burn reads as a different shape, at the
    // same evidence.
    let creatures = deck(&pack, &[("Grizzly Bears", 12)]);
    let seen = CompositionSummary::of_seen(&pack, &creatures, pool);
    assert_eq!(seen.evidence(), Evidence::Many);
    assert_ne!(seen.bucket(), many.bucket());
}

/// Decks of different shapes land in different buckets, and the bucket says
/// what it means: creature share and curve, never which cards.
#[test]
fn a_decks_shape_decides_its_bucket_and_its_cards_do_not() {
    let pack = pack();
    let creatures = deck(&pack, &[("Forest", 20), ("Grizzly Bears", 20)]);
    let expensive = deck(&pack, &[("Forest", 20), ("Craw Wurm", 20)]);
    let spells = deck(&pack, &[("Mountain", 20), ("Lightning Bolt", 20)]);
    let (creatures, expensive, spells) = (
        CompositionSummary::of_deck(&pack, &creatures),
        CompositionSummary::of_deck(&pack, &expensive),
        CompositionSummary::of_deck(&pack, &spells),
    );
    for summary in [creatures, expensive, spells] {
        assert!(summary.bucket() < COMPOSITION_BUCKETS);
        assert_eq!(summary.evidence(), Evidence::Disclosed);
    }
    // Cheap creatures and expensive creatures are the same share and a
    // different curve; creatures and burn are a different share.
    assert_ne!(creatures.bucket(), expensive.bucket());
    assert_ne!(creatures.bucket(), spells.bucket());
    // Two different cheap-creature decks read the same, which is the point:
    // a shape generalizes to a list the corpus never saw.
    let other = deck(&pack, &[("Plains", 20), ("Savannah Lions", 20)]);
    assert_eq!(
        CompositionSummary::of_deck(&pack, &other).bucket(),
        creatures.bucket()
    );
}

/// Collects every key an encoder emits.
#[derive(Default)]
struct Keys(Vec<TokenKey>);

impl TokenSink for Keys {
    fn push(&mut self, key: TokenKey) {
        self.0.push(key);
    }
}

/// The constraint the strategy sets, enforced rather than described: the
/// composition families have more than one part, so a summary can only ever
/// reach a weight crossed with something else.
///
/// A family whose only part were the summary would emit one token per
/// position, identical for every candidate at a decision, and shift them all
/// by the same weight. Three fits have already lost to that.
#[test]
fn composition_never_forms_a_token_by_itself() {
    let definitions = 512;
    for family in [
        Family::CompositionRace,
        Family::CompositionAttack,
        Family::CompositionHand,
    ] {
        let bounds = family.part_bounds(definitions);
        assert_eq!(
            bounds[0],
            COMPOSITION_BUCKETS,
            "{} should lead with the summary",
            family.label()
        );
        let crossed: u32 = bounds[1..].iter().product();
        assert!(
            crossed > 1,
            "{} would be a token of the summary alone",
            family.label()
        );
    }
}

/// Telling the encoder what the opponent plays changes which tokens come
/// out, and changes nothing about the families that do not cross with it.
#[test]
fn a_disclosed_deck_moves_only_the_composition_families() {
    let pack = pack();
    let (observation, actor) = position(&pack);
    let summary = CompositionSummary::of_deck(
        &pack,
        &deck(&pack, &[("Mountain", 20), ("Lightning Bolt", 20)]),
    );
    let mut blind = Keys::default();
    Encoder::new(&pack).encode(&observation, actor, &mut blind);
    let mut told = Keys::default();
    Encoder::new(&pack)
        .against(summary)
        .encode(&observation, actor, &mut told);
    let composition = |keys: &[TokenKey]| {
        keys.iter()
            .filter(|key| {
                matches!(
                    key.family,
                    Family::CompositionRace | Family::CompositionAttack | Family::CompositionHand
                )
            })
            .copied()
            .collect::<Vec<_>>()
    };
    let others = |keys: &[TokenKey]| {
        keys.iter()
            .filter(|key| {
                !matches!(
                    key.family,
                    Family::CompositionRace | Family::CompositionAttack | Family::CompositionHand
                )
            })
            .copied()
            .collect::<Vec<_>>()
    };
    assert_eq!(others(&blind.0), others(&told.0), "the rest of the schema");
    assert_ne!(
        composition(&blind.0),
        composition(&told.0),
        "the summary has to reach the tokens"
    );
    assert!(!composition(&told.0).is_empty());
}

/// What a capture records is what play reads. The capture encodes through
/// `LinearEvaluator::slots`, so if that is exactly the encoding `evaluate`
/// prices, a trained token and a played one cannot drift apart -- which they
/// did once, when the capture disclosed every list and play disclosed none.
#[test]
fn the_slots_a_capture_records_are_the_ones_evaluation_reads() {
    use crate::bot_search::features::TOKEN_SLOTS;
    use crate::bot_search::{
        LinearEvaluator, LinearModel, SCORE_PER_LOGIT, SearchEvaluator, WEIGHT_SCALE,
    };

    let pack = pack();
    let (observation, actor) = position(&pack);
    // Varied weights, so a slot missing or extra on either side moves the sum.
    let weights: Vec<i32> = (0..TOKEN_SLOTS)
        .map(|slot| i32::try_from(slot % 13).expect("small") - 6)
        .collect();
    let model = LinearModel::from_weights(weights).expect("table length");
    let scale = SCORE_PER_LOGIT / WEIGHT_SCALE;
    let disclosed = CompositionSummary::of_deck(&pack, &deck(&pack, &[("Lightning Bolt", 20)]));
    let narrow_pool =
        CompositionSummary::of_definition_pool(&pack, deck(&pack, &[("Craw Wurm", 1)]));
    for evaluator in [
        LinearEvaluator::new(pack.clone(), model.clone()),
        LinearEvaluator::new(pack.clone(), model.clone()).against(disclosed),
        LinearEvaluator::new(pack.clone(), model.clone()).with_pool(narrow_pool),
    ] {
        let raw = model.raw(&evaluator.slots(&observation, actor));
        let expected = crate::bot_search::SearchScore::heuristic(
            i32::try_from((raw * scale).clamp(-600_000, 600_000)).expect("clamped"),
        );
        assert_eq!(evaluator.evaluate(&observation, actor), expected);
    }
    // And the two regimes really are different encodings, or the capture's
    // disclosed half would teach nothing the undisclosed half does not.
    let blind = LinearEvaluator::new(pack.clone(), LinearModel::zeros());
    let told = LinearEvaluator::new(pack.clone(), LinearModel::zeros()).against(disclosed);
    let narrowed = LinearEvaluator::new(pack.clone(), LinearModel::zeros()).with_pool(narrow_pool);
    assert_ne!(
        blind.slots(&observation, actor),
        told.slots(&observation, actor)
    );
    assert_ne!(
        blind.slots(&observation, actor),
        narrowed.slots(&observation, actor)
    );
}
