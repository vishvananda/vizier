use std::collections::{BTreeMap, BTreeSet};
use vizier_engine::destruction::{Rules, Step, plan};

#[derive(Default)]
struct World {
    redirects: BTreeMap<u8, u8>,
    immune: Vec<u8>,
    awaiting: Vec<u8>,
    visited: Vec<u8>,
    redirected: Vec<bool>,
}

impl Rules for World {
    type Object = u8;
    type Mutation = u8;
    type Replacement = u8;
    type Error = u8;

    fn destruction(
        &mut self,
        object: u8,
        applied: &BTreeSet<u8>,
        redirected: bool,
    ) -> Result<Step<u8, u8, u8>, u8> {
        self.visited.push(object);
        self.redirected.push(redirected);
        if self.awaiting.contains(&object) {
            return Err(object);
        }
        Ok(if self.immune.contains(&object) {
            Step::Prevent
        } else if let Some(replacement) = self
            .redirects
            .get(&object)
            .filter(|_| !applied.contains(&object))
        {
            Step::Replace {
                key: object,
                mutations: vec![object],
                destroy: Some(*replacement),
            }
        } else {
            Step::Destroy
        })
    }

    fn reapplied_replacement(&self) -> u8 {
        255
    }
}

pub(crate) fn replacements_join_the_original_batch_without_duplicate_destruction() {
    let mut world = World {
        redirects: [(1, 2), (3, 4), (4, 5)].into(),
        immune: vec![5],
        ..World::default()
    };
    let result = plan(&mut world, [1, 2, 3, 1]).expect("plan");
    assert_eq!(result.destroyed, [2]);
    assert_eq!(result.mutations, [1, 3, 4]);
    assert_eq!(world.visited, [1, 2, 3, 4, 5]);
    let mut cycle = World {
        redirects: [(1, 2), (2, 1)].into(),
        ..World::default()
    };
    let result = plan(&mut cycle, [1]).expect("cycle terminates after each replacement once");
    assert_eq!(result.destroyed, [1]);
    assert_eq!(result.mutations, [1, 2]);
    assert_eq!(cycle.visited, [1, 2, 1]);
    assert_eq!(cycle.redirected, [false, true, true]);
}

pub(crate) fn unresolved_choices_return_no_partial_plan() {
    let mut world = World {
        awaiting: vec![2],
        ..World::default()
    };
    assert!(matches!(plan(&mut world, [1, 2, 3]), Err(2)));
    assert_eq!(world.visited, [1, 2]);
}
