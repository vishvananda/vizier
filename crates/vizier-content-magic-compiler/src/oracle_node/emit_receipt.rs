//! Give one operation of the innermost block a readable result, when a later
//! instruction asks what it did. Each rewrite scans that block once.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::gather::Gather as _;
use vizier_rules::{
    ActionKind, Capability, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind,
    QueryKind, RegionKind, Register, ValueType,
};

use super::Emitter;

impl Emitter {
    /// A reference to the discovered card depends on it existing. Guard just
    /// the instruction reading that result. A card with mana value zero still
    /// exists, and unrelated instructions after a miss still run.
    pub(in crate::oracle_node) fn guard_discovered_read(&mut self, mark: super::Mark) {
        let start = self.prelude_end + mark.body;
        if !self.at_root()
            || !self.operations.iter().skip(start).any(|op| {
                matches!(
                    op,
                    Operation::LoadCapture {
                        capture_tag: vizier_rules::DISCOVERED_MANA_VALUE_CAPTURE,
                        ..
                    }
                )
            })
        {
            return;
        }
        let then_operations = self.take_since(start);
        let condition = self.register(ValueType::Bool);
        self.push(Operation::LoadCapture {
            out: condition,
            capture_tag: vizier_rules::DISCOVERED_CARD_CAPTURE,
        });
        self.push(Operation::If {
            condition,
            then_operations,
            else_operations: Vec::new(),
        });
    }

    /// Whether an earlier part of this path asks several players at once. A
    /// closed sibling branch of a condition does not precede this place. The
    /// work is linear in the program.
    pub(in crate::oracle_node) fn asks_players(&self) -> bool {
        fn asks(operation: &Operation) -> bool {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::PlayersObjectSelection,
                    ..
                }
            ) || vizier_rules::register_flow::blocks(operation)
                .into_iter()
                .any(|block| block.iter().any(asks))
        }
        self.effects().any(asks)
    }

    /// The number of open nested blocks.
    pub(in crate::oracle_node) fn depth(&self) -> usize {
        self.blocks.len()
    }

    /// Whether nothing has moved an object since the program loaded this
    /// chosen value, so each chosen object is still the one that was chosen
    /// (rule 400.7). A change of a life total or a reveal moves none.
    pub(in crate::oracle_node) fn unchanged_since(&self, value: Register) -> bool {
        let mut loaded = false;
        for operation in self.open_operations() {
            if loaded {
                if !super::silent(operation)
                    && !matches!(
                        operation,
                        Operation::LoadCapture { .. }
                            // Answering a Boolean question moves no object.
                            | Operation::Choose { kind: vizier_rules::DecisionKind::Boolean, .. }
                            | Operation::ProposeEvent {
                                // A reveal moves nothing (rule 701.20b).
                                kind: ProposalKind::LifeChange | ProposalKind::Reveal,
                                ..
                            }
                            | Operation::ApplyAction {
                                kind: ActionKind::ObjectSelection
                                    | ActionKind::PlayersObjectSelection
                                    | ActionKind::InspectHand,
                                ..
                            }
                    )
                {
                    return false;
                }
            } else {
                loaded = matches!(operation, Operation::LoadCapture { out, .. } if *out == value);
            }
        }
        loaded
    }

    /// Each operation of the program and of its open blocks.
    pub(in crate::oracle_node) fn open_operations(&self) -> impl Iterator<Item = &Operation> {
        self.operations.iter().chain(self.blocks.iter().flatten())
    }

    /// The blocks that a rewrite can change: each open block, from the
    /// innermost one, then the program. A value that an open block holds is
    /// visible to the blocks that open inside it.
    pub(in crate::oracle_node) fn levels(&self) -> impl Iterator<Item = &[Operation]> {
        self.blocks
            .iter()
            .rev()
            .map(Vec::as_slice)
            .chain(std::iter::once(self.operations.as_slice()))
    }

    /// Replace this move with the result-bearing move of the same objects and
    /// return the arrivals (rules 400.7 and 608.2c).
    pub(in crate::oracle_node) fn made_arrivals(&mut self, made: &Operation) -> Option<Register> {
        self.made_move(made).map(|(_, arrivals)| arrivals)
    }

    /// The same replacement, with the proposal that takes the place of the
    /// move. The proposal's result holds the departures (rule 608.2h).
    pub(in crate::oracle_node) fn made_move(
        &mut self,
        made: &Operation,
    ) -> Option<(Operation, Register)> {
        if let Some(batch) = super::super::move_results::batch_move(made) {
            let (replacement, proposal, arrivals) = self.batch_arrivals(batch)?;
            return self
                .replace_made(made, replacement)
                .then_some((proposal, arrivals));
        }
        if let Operation::ProposeEventWithResult {
            out,
            kind: ProposalKind::ZoneMove,
            ..
        } = made
        {
            let arrivals = self.loaded_arrivals(made, *out)?;
            return Some((made.clone(), arrivals));
        }
        if let Operation::ApplyAction {
            kind: ActionKind::CounteredObjectRelocation,
            inputs,
            ..
        } = made
        {
            return self.move_then_counters(made, inputs);
        }
        if countered_loop(made).is_some() {
            return self.move_set_then_counters(made);
        }
        let Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs,
        } = made
        else {
            return None;
        };
        let [target, region, controller] = inputs.as_slice() else {
            return None;
        };
        // The one object is an announced target or an object that the program
        // holds. The move of the set leaves out an object that is gone, as the
        // plain move does.
        let (mut reads, object) = self.held_object(*target)?;
        let set = self.register(ValueType::ObjectSet);
        let (moves, arrivals) = self.move_arrivals(set, *region, *controller, None)?;
        let proposal = moves[1].clone();
        reads.push(Operation::AsObjectSet {
            out: set,
            input: object,
        });
        let replacement = reads.into_iter().chain(moves).gather();
        self.replace_made(made, replacement)
            .then_some((proposal, arrivals))
    }

    /// The relocation of one object into exile with counters reports no
    /// arrival. Put the plain move in its place, and the same counters on
    /// what arrived (rule 122.6).
    fn move_then_counters(
        &mut self,
        made: &Operation,
        inputs: &[Register],
    ) -> Option<(Operation, Register)> {
        let &[object, region, controller, _, _, _, _, counter, count, _] = inputs else {
            return None;
        };
        let (mut reads, object) = self.held_object(object)?;
        let set = self.register(ValueType::ObjectSet);
        reads.push(Operation::AsObjectSet {
            out: set,
            input: object,
        });
        self.move_with_counters(made, reads, set, [region, controller, counter, count])
    }

    /// The same for the loop that relocates each card of a set.
    fn move_set_then_counters(&mut self, made: &Operation) -> Option<(Operation, Register)> {
        let (set, reads, inputs) = countered_loop(made)?;
        let &[_, region, controller, _, _, _, _, counter, count, _] = inputs else {
            return None;
        };
        self.move_with_counters(made, reads, set, [region, controller, counter, count])
    }

    fn move_with_counters(
        &mut self,
        made: &Operation,
        mut replacement: Vec<Operation>,
        set: Register,
        [region, controller, counter, count]: [Register; 4],
    ) -> Option<(Operation, Register)> {
        let (moves, arrivals) = self.move_arrivals(set, region, controller, None)?;
        let proposal = moves[1].clone();
        replacement.extend(moves);
        let item = self.register(ValueType::Object);
        let target = self.register(ValueType::Target);
        replacement.push(Operation::ForEach {
            collection: arrivals,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::AsTarget {
                    out: target,
                    input: item,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    inputs: vec![target, counter, count],
                },
            ],
        });
        if !self.replace_made(made, replacement) {
            return None;
        }
        self.retire_action(ActionKind::CounteredObjectRelocation);
        Some((proposal, arrivals))
    }

    /// The object of a move operand, which is an announced target or an
    /// object that the program holds, and the reads that give it.
    fn held_object(&mut self, operand: Register) -> Option<(Vec<Operation>, Register)> {
        if operand.value_type == ValueType::Object {
            return Some((Vec::new(), operand));
        }
        if operand.value_type != ValueType::Target {
            return None;
        }
        let object = self.register(ValueType::Object);
        self.require(Capability::StateQuery);
        let read = Operation::Query {
            out: object,
            kind: QueryKind::TargetObject,
            inputs: vec![operand],
        };
        Some((vec![read], object))
    }

    /// Put one movement of the chosen cards to a hand in the place of `made`,
    /// with its arrivals.
    pub(in crate::oracle_node) fn chosen_to_hand(
        &mut self,
        made: &Operation,
        cards: Register,
        controller: Register,
    ) -> Option<(Operation, Register)> {
        let region = self.register(ValueType::Region);
        let (moves, arrivals) = self.move_arrivals(cards, region, controller, None)?;
        let proposal = moves[1].clone();
        let hand = Operation::ResolveRegion {
            out: region,
            kind: RegionKind::Hand,
            owner: Some(controller),
        };
        let replacement = std::iter::once(hand).chain(moves).gather();
        self.replace_made(made, replacement)
            .then_some((proposal, arrivals))
    }

    /// The result-bearing move of the same set: the operations that take the
    /// place of the plain move, its proposal and its arrivals.
    pub(in crate::oracle_node) fn batch_arrivals(
        &mut self,
        batch: super::super::move_results::Batch,
    ) -> Option<(Vec<Operation>, Operation, Register)> {
        let (mut moves, arrivals) =
            self.move_arrivals(batch.cards, batch.region, batch.controller, None)?;
        if let Some(tapped) = batch.tapped {
            let Operation::ProposeEventWithResult { inputs, .. } = &mut moves[1] else {
                return None;
            };
            *inputs.get_mut(4)? = tapped;
        }
        let proposal = moves[1].clone();
        let replacement = batch.reads.into_iter().chain(moves).gather();
        Some((replacement, proposal, arrivals))
    }

    /// Whether this move takes one object, so its arrivals can be read as
    /// "that card". A result-bearing move takes a set.
    pub(in crate::oracle_node) fn moves_one_object(&self, made: &Operation) -> bool {
        let Operation::ProposeEventWithResult { inputs, .. } = made else {
            return true;
        };
        let moved = inputs.first();
        self.blocks
            .iter()
            .flatten()
            .chain(&self.operations)
            .any(|operation| {
                matches!(operation, Operation::AsObjectSet { out, .. } if Some(out) == moved)
            })
    }

    /// The arrivals of a move that already has its result. The load follows
    /// the move in the same block; a move without one gets it here.
    fn loaded_arrivals(&mut self, made: &Operation, departed: Register) -> Option<Register> {
        let capture = vizier_rules::zone_move_arrivals_capture(departed)?;
        self.loaded_move_capture(made, capture)
    }

    /// The objects that the move or destruction with the result `departed`
    /// put into a graveyard, as they last existed (rule 608.2h). The work is
    /// linear in the program.
    pub(in crate::oracle_node) fn graveyard_departures(
        &mut self,
        departed: Register,
    ) -> Option<Register> {
        fn departs(operation: &Operation, departed: Register) -> bool {
            matches!(operation, Operation::ProposeEventWithResult {
                out,
                kind: ProposalKind::ZoneMove | ProposalKind::DestroyObjects,
                ..
            } if *out == departed)
        }
        // A branch makes its operations once. A loop does not.
        fn offered(operation: &Operation, departed: Register) -> bool {
            let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            else {
                return false;
            };
            then_operations
                .iter()
                .chain(else_operations)
                .any(|inner| departs(inner, departed) || offered(inner, departed))
        }
        let visible = || {
            self.blocks
                .last()
                .into_iter()
                .flatten()
                .chain(&self.operations)
        };
        let capture = vizier_rules::graveyard_departures_capture(departed)?;
        let made = visible()
            .find(|operation| departs(operation, departed))
            .cloned();
        if let Some(made) = made {
            return self.loaded_move_capture(&made, capture);
        }
        if !visible().any(|operation| offered(operation, departed)) {
            return None;
        }
        // The departures are read where the branch has ended.
        self.capture(capture);
        let out = self.register(ValueType::ObjectSet);
        self.push(Operation::LoadCapture {
            out,
            capture_tag: capture.tag,
        });
        Some(out)
    }

    /// The load of a set that the engine writes as it commits `made`.
    fn loaded_move_capture(
        &mut self,
        made: &Operation,
        capture: vizier_rules::CaptureSpec,
    ) -> Option<Register> {
        let block = self
            .levels()
            .find(|block| block.contains(made))
            .unwrap_or(&self.operations);
        let loaded = block.iter().find_map(|operation| {
            if let Operation::LoadCapture { out, capture_tag } = operation
                && *capture_tag == capture.tag
            {
                Some(*out)
            } else {
                None
            }
        });
        if loaded.is_some() {
            return loaded;
        }
        self.capture(capture);
        let out = self.register(ValueType::ObjectSet);
        let load = Operation::LoadCapture {
            out,
            capture_tag: capture.tag,
        };
        self.insert_after(made, vec![load]).then_some(out)
    }

    /// The committed size of the change that this counter proposal makes.
    pub(in crate::oracle_node) fn made_count(&mut self, made: &Operation) -> Option<Register> {
        if let Operation::ProposeEventWithResult {
            out,
            kind: ProposalKind::CounterChange,
            ..
        } = made
        {
            return Some(*out);
        }
        let Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        } = made
        else {
            return None;
        };
        let out = self.register(ValueType::Int);
        let replacement = vec![Operation::ProposeEventWithResult {
            out,
            kind: ProposalKind::CounterChange,
            inputs: inputs.clone(),
        }];
        self.replace_made(made, replacement).then_some(out)
    }

    /// Put reads just before this operation.
    pub(in crate::oracle_node) fn insert_before(
        &mut self,
        made: &Operation,
        mut reads: Vec<Operation>,
    ) -> bool {
        reads.push(made.clone());
        self.replace_made(made, reads)
    }

    /// Put reads just after this operation, so that every later instruction
    /// can use their registers.
    pub(in crate::oracle_node) fn insert_after(
        &mut self,
        made: &Operation,
        reads: Vec<Operation>,
    ) -> bool {
        let replacement = std::iter::once(made.clone()).chain(reads).gather();
        self.replace_made(made, replacement)
    }

    /// Add operations right after the load of `loaded`, also when a later
    /// block holds the reader.
    pub(in crate::oracle_node) fn insert_after_load(
        &mut self,
        loaded: Register,
        reads: Vec<Operation>,
    ) -> bool {
        let load = self
            .operations
            .iter()
            .chain(self.blocks.iter().flatten())
            .find(|operation| matches!(operation, Operation::LoadCapture { out, .. } if *out == loaded))
            .cloned();
        load.is_some_and(|load| self.insert_after(&load, reads))
    }

    /// Put other operations in the place of this one.
    pub(in crate::oracle_node) fn replace_operation(
        &mut self,
        made: &Operation,
        replacement: Vec<Operation>,
    ) -> bool {
        self.replace_made(made, replacement)
    }

    /// Put other operations in the place of one that a closed branch of the
    /// program holds. A loop is no branch.
    pub(in crate::oracle_node) fn replace_in_branch(
        &mut self,
        made: &Operation,
        replacement: Vec<Operation>,
    ) -> bool {
        fn holder<'a>(
            block: &'a mut Vec<Operation>,
            made: &Operation,
        ) -> Option<&'a mut Vec<Operation>> {
            if block.contains(made) {
                return Some(block);
            }
            block.iter_mut().find_map(|operation| {
                let Operation::If {
                    then_operations,
                    else_operations,
                    ..
                } = operation
                else {
                    return None;
                };
                holder(then_operations, made).or_else(|| holder(else_operations, made))
            })
        }
        let top = self.operations.contains(made);
        if top {
            return self.replace_made(made, replacement);
        }
        let Some(block) = holder(&mut self.operations, made) else {
            return false;
        };
        let Some(index) = block.iter().rposition(|operation| operation == made) else {
            return false;
        };
        self.replaced.push((made.clone(), replacement.clone()));
        block.splice(index..=index, replacement);
        true
    }

    /// The replaced operations, each with what took its place, oldest first.
    pub(in crate::oracle_node) fn replacements(&self) -> &[(Operation, Vec<Operation>)] {
        &self.replaced
    }

    /// Whether this is an operation of the program itself, not one of an open
    /// or closed branch or loop.
    pub(in crate::oracle_node) fn in_program(&self, made: &Operation) -> bool {
        self.operations[self.prelude_end..].contains(made)
    }

    /// Everything emitted before `made`, which can be in an open block.
    pub(in crate::oracle_node) fn emitted_before<'a>(
        &'a self,
        made: &'a Operation,
    ) -> Option<impl Iterator<Item = &'a Operation>> {
        let all = || self.operations.iter().chain(self.blocks.iter().flatten());
        let index = all().position(|operation| operation == made)?;
        Some(all().take(index))
    }

    /// The load that gives the program this register.
    pub(in crate::oracle_node) fn load_of(&self, loaded: Register) -> Option<Operation> {
        self.operations
            .iter()
            .find(|operation| matches!(operation, Operation::LoadCapture { out, .. } if *out == loaded))
            .cloned()
    }

    /// Drop the capability of an action that the program no longer has.
    pub(in crate::oracle_node) fn retire_action(&mut self, kind: ActionKind) {
        fn holds(operation: &Operation, wanted: ActionKind) -> bool {
            matches!(operation, Operation::ApplyAction { kind, .. } if *kind == wanted)
                || vizier_rules::register_flow::blocks(operation)
                    .into_iter()
                    .any(|block| block.iter().any(|inner| holds(inner, wanted)))
        }
        if !self
            .operations
            .iter()
            .chain(self.blocks.iter().flatten())
            .any(|operation| holds(operation, kind))
        {
            self.capabilities.remove(&Capability::CoreAction(kind));
        }
    }

    /// Splice the block that holds the operation, the innermost one or the
    /// program itself, and keep the noted positions of the program.
    fn replace_made(&mut self, made: &Operation, replacement: Vec<Operation>) -> bool {
        let holder = self
            .blocks
            .iter_mut()
            .rev()
            .find(|block| block.contains(made));
        let inner = holder.is_some();
        let block = holder.unwrap_or(&mut self.operations);
        let Some(index) = block.iter().rposition(|operation| operation == made) else {
            return false;
        };
        let added = replacement.len().saturating_sub(1);
        // Reads that go before the operation move it, and with it the place
        // that a pending move of it names.
        let lead = replacement
            .iter()
            .position(|operation| operation == made)
            .unwrap_or(0);
        self.replaced.push((made.clone(), replacement.clone()));
        block.splice(index..=index, replacement);
        if !inner && index >= self.prelude_end {
            let offset = index - self.prelude_end;
            for position in self
                .pending_moves
                .values_mut()
                .chain(self.departures.values_mut())
            {
                if *position > offset {
                    *position += added;
                } else if *position == offset {
                    *position += lead;
                }
            }
        }
        true
    }
}

/// A loop that puts each card of a set into exile with counters: the set, the
/// constant reads of the loop and the operands of its relocation. `None` is
/// a loop that reads more for each card.
pub(in crate::oracle_node) fn countered_loop(
    made: &Operation,
) -> Option<(Register, Vec<Operation>, &[Register])> {
    let Operation::ForEach {
        collection,
        item,
        operations,
        ..
    } = made
    else {
        return None;
    };
    let mut reads = Vec::new();
    let mut relocation = None;
    for operation in operations {
        if let Operation::ApplyAction {
            kind: ActionKind::CounteredObjectRelocation,
            inputs,
            ..
        } = operation
        {
            if relocation.replace(inputs.as_slice()).is_some() {
                return None;
            }
        } else if matches!(
            operation,
            Operation::ConstInt { .. }
                | Operation::ConstBool { .. }
                | Operation::ResolveRegion { owner: None, .. }
        ) {
            reads.push(operation.clone());
        } else if !matches!(operation, Operation::AsTarget { input, .. } if input == item) {
            return None;
        }
    }
    relocation.map(|inputs| (*collection, reads, inputs))
}
