//! Objects that each stand for a description of their own (rule 608.2d), such
//! as "sacrifices a creature and a planeswalker". An object with both types
//! stands for one of them. The most such objects is the size of a largest
//! matching of objects to descriptions, and a greedy choice that keeps the
//! matching possible reaches it.
//!
//! Work: for each object one augmenting path, which visits each of at most
//! `MAXIMUM_DESCRIPTIONS` descriptions once.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_core::ObjectId;

/// How many answers the generator builds. Each starts at another candidate.
const ANSWERS: usize = 16;

/// The members of each description and the object that holds each one.
struct Matching<'a> {
    members: Vec<BTreeSet<&'a ObjectId>>,
    holder: Vec<Option<usize>>,
    taken: Vec<ObjectId>,
}

impl<'a> Matching<'a> {
    fn new(descriptions: &'a [Vec<ObjectId>]) -> Self {
        Self {
            members: descriptions
                .iter()
                .map(|description| description.iter().collect())
                .collect(),
            holder: vec![None; descriptions.len()],
            taken: Vec::new(),
        }
    }

    /// Take the object if each taken object still can have a description of
    /// its own.
    fn take(&mut self, object: ObjectId) -> bool {
        if self.taken.len() >= self.members.len() {
            return false;
        }
        self.taken.push(object);
        let mut tried = vec![false; self.members.len()];
        let placed = self.place(self.taken.len() - 1, &mut tried);
        if !placed {
            self.taken.pop();
        }
        placed
    }

    /// One augmenting path of the matching.
    fn place(&mut self, object: usize, tried: &mut [bool]) -> bool {
        for description in 0..self.members.len() {
            if tried[description] || !self.members[description].contains(&self.taken[object]) {
                continue;
            }
            tried[description] = true;
            if self.holder[description].is_none_or(|other| self.place(other, tried)) {
                self.holder[description] = Some(object);
                return true;
            }
        }
        false
    }
}

/// The most of these objects that an answer can hold.
pub(in crate::game) fn most(descriptions: &[Vec<ObjectId>], objects: &BTreeSet<ObjectId>) -> usize {
    let mut matching = Matching::new(descriptions);
    for &object in objects {
        matching.take(object);
    }
    matching.taken.len()
}

/// Whether each object of an answer stands for a description of its own.
pub(in crate::game) fn stand_apart(descriptions: &[Vec<ObjectId>], answer: &[ObjectId]) -> bool {
    let mut matching = Matching::new(descriptions);
    answer.iter().all(|&object| matching.take(object))
}

/// A few largest answers, built greedily and not by listing subsets.
pub(in crate::game) fn answers(
    descriptions: &[Vec<ObjectId>],
    candidates: &[ObjectId],
) -> Vec<Vec<ObjectId>> {
    let mut found = BTreeSet::new();
    for first in 0..candidates.len().min(ANSWERS) {
        let mut matching = Matching::new(descriptions);
        for offset in 0..candidates.len() {
            matching.take(candidates[(first + offset) % candidates.len()]);
        }
        let mut answer = matching.taken;
        answer.sort_unstable();
        found.insert(answer);
    }
    found.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_of_two_descriptions_leaves_the_other_to_a_second_object() {
        let [both, creature] = [1, 2].map(|slot| ObjectId::from_parts(slot, 1));
        let descriptions = vec![vec![both, creature], vec![both]];
        let all = BTreeSet::from([both, creature]);
        assert_eq!(most(&descriptions, &all), 2);
        assert!(stand_apart(&descriptions, &[creature, both]));
        assert_eq!(most(&descriptions, &BTreeSet::from([both])), 1);
        assert_eq!(most(&descriptions, &BTreeSet::from([creature])), 1);
        assert_eq!(
            answers(&descriptions, &[both, creature]),
            vec![vec![both, creature]]
        );
    }
}
