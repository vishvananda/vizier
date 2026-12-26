//! Whether a program orders only library cards that the chooser was shown.
//!
//! A look or a reveal gives a player the cards that the player then orders
//! (rule 608.2c). The order of another player's cards is a choice only for a
//! player who saw exactly those cards.

use std::collections::{BTreeMap, BTreeSet};

use crate::choice_prefix::changes_reads;
use crate::register_flow::blocks;
use crate::{
    ActionKind, Operation, Program, ProposalKind, RegionKind, Register, SELECTED_OBJECTS_CAPTURE,
    SelectorKind,
};

/// Whether the chooser of each ordered selection of this program was shown all
/// of its candidates. Work: one visit of each operation.
#[must_use]
pub fn ordered_selections_are_seen(program: &Program) -> bool {
    Sight::default().walk(&program.operations)
}

/// Whether one register names the chooser of every library selection of this
/// program. Work: one visit of each operation.
#[must_use]
pub fn one_selection_chooser(program: &Program) -> bool {
    let mut choosers = BTreeSet::new();
    let mut pending = vec![program.operations.as_slice()];
    while let Some(operations) = pending.pop() {
        for operation in operations {
            if let Operation::ApplyAction {
                kind: ActionKind::BindLibrarySelection,
                inputs,
                ..
            } = operation
                && let Some(chooser) = inputs.first()
            {
                choosers.insert(chooser.index);
            }
            pending.extend(blocks(operation));
        }
    }
    choosers.len() == 1
}

/// The players who saw every card of one set. `None` is every player.
type Viewers = Option<BTreeSet<u16>>;

#[derive(Clone, Default)]
struct Sight {
    sets: BTreeMap<u16, Viewers>,
    libraries: BTreeMap<u16, u16>,
    /// The registers that hold a constant false.
    unordered: BTreeSet<u16>,
    /// Looks at a number of top cards: viewer, owner and count. An effect that
    /// follows can change the cards at those positions.
    looks: Vec<(u16, u16, u16)>,
    /// The viewers of the candidates of the last selection.
    offered: Option<Viewers>,
}

impl Sight {
    fn viewers(&self, set: Register) -> Viewers {
        self.sets
            .get(&set.index)
            .cloned()
            .unwrap_or_else(|| Some(BTreeSet::new()))
    }

    fn walk(&mut self, operations: &[Operation]) -> bool {
        for operation in operations {
            if !self.step(operation) {
                return false;
            }
            // A block can be skipped or repeated, so what it shows stays in it.
            if !blocks(operation)
                .into_iter()
                .all(|block| self.clone().walk(block))
            {
                return false;
            }
        }
        true
    }

    fn step(&mut self, operation: &Operation) -> bool {
        let selection = matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::BindLibrarySelection,
                ..
            }
        );
        // A reorder reads the looks before it moves the cards.
        let reorder = matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ReorderRegionTop,
                ..
            }
        );
        if !selection && !reorder && changes_reads(operation) {
            self.looks.clear();
        }
        if let Operation::ConstBool { out, value: false } = operation {
            self.unordered.insert(out.index);
        } else if let Operation::ResolveRegion {
            out,
            kind: RegionKind::Library,
            owner: Some(owner),
        } = operation
        {
            self.libraries.insert(out.index, owner.index);
        } else if let Operation::Select {
            out,
            selector,
            inputs,
            ..
        } = operation
        {
            self.select(*out, *selector, inputs);
        } else if let Operation::SelectMatching { out, objects, .. } = operation {
            let viewers = self.viewers(*objects);
            self.sets.insert(out.index, viewers);
        } else if let Operation::LoadCapture { out, capture_tag } = operation
            && *capture_tag == SELECTED_OBJECTS_CAPTURE
        {
            let viewers = self
                .offered
                .clone()
                .unwrap_or_else(|| Some(BTreeSet::new()));
            self.sets.insert(out.index, viewers);
        } else if let Operation::ProposeEvent {
            kind: ProposalKind::Reveal,
            inputs,
        } = operation
            && let Some(cards) = inputs.first()
        {
            self.sets.insert(cards.index, None);
        } else if let Operation::ApplyAction { kind, inputs, .. } = operation {
            return self.action(*kind, inputs);
        }
        true
    }

    fn select(&mut self, out: Register, selector: SelectorKind, inputs: &[Register]) {
        let viewers = if selector == SelectorKind::TopObjectsInRegion
            // A mill names its miller after the two operands of a look.
            && let [region, count, ..] = inputs
        {
            let owner = self.libraries.get(&region.index);
            Some(
                self.looks
                    .iter()
                    .filter(|(_, player, seen)| Some(player) == owner && *seen == count.index)
                    .map(|(viewer, _, _)| *viewer)
                    .collect(),
            )
        } else if selector == SelectorKind::ObjectsInSetInRegion
            && let [cards, _] = inputs
        {
            self.viewers(*cards)
        } else if selector == SelectorKind::ObjectSetUnion
            && let [first, second] = inputs
        {
            match (self.viewers(*first), self.viewers(*second)) {
                (None, other) | (other, None) => other,
                (Some(first), Some(second)) => Some(&first & &second),
            }
        } else {
            return;
        };
        self.sets.insert(out.index, viewers);
    }

    fn action(&mut self, kind: ActionKind, inputs: &[Register]) -> bool {
        if kind == ActionKind::InspectLibraryTop
            && let [viewer, player, seen] = inputs
        {
            // The third operand is the cards themselves or their number.
            if seen.value_type == crate::ValueType::ObjectSet {
                let mut viewers = self.viewers(*seen);
                if let Some(viewers) = &mut viewers {
                    viewers.insert(viewer.index);
                }
                self.sets.insert(seen.index, viewers);
            } else {
                self.looks.push((viewer.index, player.index, seen.index));
            }
            return true;
        }
        if kind == ActionKind::ReorderRegionTop
            && let [chooser, region, count, ..] = inputs
        {
            // The order of another player's top cards follows a look at them.
            let seen = self.libraries.get(&region.index).is_none_or(|owner| {
                *owner == chooser.index
                    || self.looks.contains(&(chooser.index, *owner, count.index))
            });
            self.looks.clear();
            return seen;
        }
        if kind == ActionKind::BindLibrarySelection {
            if let [_, candidates, _] = inputs {
                self.offered = Some(self.viewers(*candidates));
            } else if let [chooser, candidates, _, _, ordered, _, ..] = inputs
                && !searches_zones(inputs)
            {
                let viewers = self.viewers(*candidates);
                let seen = self.unordered.contains(&ordered.index)
                    || viewers
                        .as_ref()
                        .is_none_or(|viewers| viewers.contains(&chooser.index));
                self.offered = Some(viewers);
                return seen;
            }
            // A search of several zones offers no order.
            self.offered = None;
        }
        true
    }
}

/// Whether the operands of a library selection state a search of several zones:
/// the library cards follow the owner there. A test of the answer starts with
/// its code instead.
#[must_use]
pub fn searches_zones(inputs: &[Register]) -> bool {
    inputs
        .get(6)
        .is_some_and(|input| input.value_type == crate::ValueType::ObjectSet)
}

/// Whether the candidates of a selection come from a look through a whole
/// library, which makes the selection a search (rule 701.23). A look at the
/// top cards is no search. Work: one visit of each operation.
#[must_use]
pub fn reads_whole_library(program: &Program, candidates: Register) -> bool {
    let mut libraries = BTreeSet::new();
    let mut whole = BTreeSet::new();
    // Blocks are read in program order, so a set is known before its readers.
    let mut pending = vec![program.operations.iter()];
    while let Some(operations) = pending.last_mut() {
        let Some(operation) = operations.next() else {
            pending.pop();
            continue;
        };
        if let Operation::ResolveRegion {
            out,
            kind: RegionKind::Library,
            ..
        } = operation
        {
            libraries.insert(out.index);
        } else if let Operation::Select {
            out,
            selector,
            inputs,
            ..
        } = operation
        {
            // These two read cards that another instruction showed.
            if !matches!(
                *selector,
                SelectorKind::TopObjectsInRegion | SelectorKind::ObjectsInSetInRegion
            ) && inputs
                .iter()
                .any(|input| libraries.contains(&input.index) || whole.contains(&input.index))
            {
                whole.insert(out.index);
            }
        } else if let Operation::SelectMatching { out, objects, .. } = operation
            && whole.contains(&objects.index)
        {
            whole.insert(out.index);
        }
        for block in blocks(operation).into_iter().rev() {
            pending.push(block.iter());
        }
    }
    whole.contains(&candidates.index)
}
