//! Every key an encoder emits is inside the bounds its family declares.
//!
//! This is the invariant the schema rests on and the one whose failure is
//! silent. A part beyond its declared bound still folds into a slot and
//! still trains, but [`Schema`](../../../examples/support/learn_schema.rs)
//! reconstructs the slot-to-family map by walking
//! `Family::ALL x part_bounds`, so a key outside the bounds belongs to no
//! family there: the ablation would not see it, the identity share would not
//! count it, and a family-targeted penalty would not reach it. Nothing would
//! fail; the reports would just quietly describe a different model.
//!
//! A capture is expensive, so this runs over positions from real play rather
//! than over one board, and it is the check to extend whenever a family is
//! added.

use vizier_core::{MatchId, PlayerId};

use super::{Encoder, TokenKey, TokenSink};
use crate::bot_search::{CompositionSummary, SearchPosition};
use crate::{MagicEngine, SimulationActionKind};

#[derive(Default)]
struct Keys(Vec<TokenKey>);

impl TokenSink for Keys {
    fn push(&mut self, key: TokenKey) {
        self.0.push(key);
    }
}

fn check(keys: &[TokenKey], definitions: u32) {
    for key in keys {
        let bounds = key.family.part_bounds(definitions);
        for (index, (part, bound)) in key.parts.iter().zip(bounds).enumerate() {
            assert!(
                *part < bound,
                "{} part {index} is {part}, declared bound {bound}",
                key.family.label()
            );
        }
    }
}

/// Plays a game and checks every key at every decision, for both seats and
/// both with and without a disclosed opponent.
#[test]
fn every_emitted_key_is_inside_its_declared_bounds() {
    let pack = crate::bench_boards::pack();
    let definitions = u32::try_from(pack.catalog().cards.len()).expect("definitions");
    let id = |name: &str| pack.id_for_name(name).expect("card");
    let green = [
        vec![id("Forest"); 16],
        vec![id("Grizzly Bears"); 12],
        vec![id("Craw Wurm"); 6],
        vec![id("Giant Growth"); 6],
    ]
    .concat();
    let red = [
        vec![id("Mountain"); 16],
        vec![id("Lightning Bolt"); 12],
        vec![id("Hurloon Minotaur"); 8],
        vec![id("Fireball"); 4],
    ]
    .concat();
    let live = MagicEngine::new_with_opening_hands(
        MatchId([19; 16]),
        [5; 32],
        pack.clone(),
        [(PlayerId(1), green.clone()), (PlayerId(2), red.clone())],
        7,
    )
    .expect("engine");
    let pool = CompositionSummary::of_pool(&pack);
    let disclosed = CompositionSummary::of_deck(&pack, &red);

    let mut root = live.omniscient_search_root();
    let mut checked = 0_u32;
    for _ in 0..400 {
        let Ok(actions) = root.legal_actions(64) else {
            break;
        };
        let Some(next) = actions
            .actions
            .iter()
            .find(|action| {
                action.steps.iter().any(|step| {
                    matches!(
                        step.kind,
                        SimulationActionKind::Attack { .. } | SimulationActionKind::Cast(_)
                    )
                })
            })
            .or_else(|| actions.actions.first())
            .cloned()
        else {
            break;
        };
        for viewer in [PlayerId(1), PlayerId(2)] {
            let observation = SearchPosition::observe(&root, viewer);
            // Undisclosed: the shape comes from the pool and from whatever
            // of the opponent's deck this position has shown.
            let mut blind = Keys::default();
            Encoder::new(&pack)
                .with_pool(pool)
                .encode(&observation, viewer, &mut blind);
            check(&blind.0, definitions);
            // Disclosed: the shape is the list.
            let mut told = Keys::default();
            Encoder::new(&pack)
                .with_pool(pool)
                .against(disclosed)
                .encode(&observation, viewer, &mut told);
            check(&told.0, definitions);
            checked += 1;
        }
        let Ok(crate::bot_search::SearchTransition::Complete { position, .. }) =
            root.fork_after(&next, 100_000)
        else {
            break;
        };
        root = position;
    }
    assert!(
        checked > 40,
        "the walk stopped too early to have checked much: {checked}"
    );
}
