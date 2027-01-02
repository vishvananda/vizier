//! What may precede a choice that a program makes while it resolves.
//!
//! The engine suspends at the choice and later rebuilds the position for a
//! recipient without applying the earlier effects again. The compiler admits
//! only the programs that this rebuild can follow, so both read one rule.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use crate::register_flow::{blocks, defines, definitions, live_at_start, reads};
use crate::{
    ActionKind, ActionSuspension, CaptureSpec, DIE_RESULT_CAPTURE, DISCARDED_CARDS_CAPTURE,
    DISCARDED_COUNT_CAPTURE, DecisionKind, FIRST_RESULT_CAPTURE, ObjectMeasure,
    ObjectSetZoneChangeMode, Operation, Program, ProgramAction, ProposalKind, QueryKind,
    REPEAT_COUNT_CAPTURE, RegionKind, Register, SELECTED_OBJECTS_CAPTURE, SelectorKind,
    UNSELECTED_OBJECTS_CAPTURE, ValueType, graveyard_departures_capture,
    zone_move_arrivals_capture,
};

#[path = "choice_prefix_loop.rs"]
mod each;
pub use each::{
    gathered_capture, gathers_colors, gathers_creature_types, loop_body, visit_captures,
    writes_its_captures,
};

#[path = "choice_prefix_move.rs"]
mod act;
pub use act::{acting_positions, acts_first, staged_act};

/// An operation that changes no state and offers no choice.
#[must_use]
pub fn read_only(operation: &Operation) -> bool {
    match operation {
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }
        | Operation::ConstSubtype { .. }
        | Operation::LoadCapture { .. }
        | Operation::Query { .. }
        | Operation::ResolveRegion { .. }
        | Operation::Select { .. }
        | Operation::SelectMatching { .. }
        | Operation::SelectEntering { .. }
        | Operation::CountMoves { .. }
        | Operation::AggregateObjects { .. }
        | Operation::ValidateTarget { .. }
        | Operation::CalculateCost { .. }
        | Operation::Capture { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::IntegerFunction { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::AsTarget { .. } => true,
        Operation::PayCost { .. }
        | Operation::Choose { .. }
        | Operation::ChooseOutsideCard { .. }
        | Operation::ProposeEvent { .. }
        | Operation::ProposeEventWithResult { .. }
        | Operation::ProposeZoneMoveThen { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::NativeCall { .. }
        | Operation::ApplyAction { .. }
        | Operation::EmitContribution { .. }
        | Operation::EmitSpellCostAdjustment { .. }
        | Operation::ChangeSpell { .. }
        | Operation::EmitPlayPermission { .. }
        | Operation::EmitProhibition { .. }
        | Operation::EmitProtection { .. }
        | Operation::EmitGraveyardExile { .. }
        | Operation::EmitDamageRule { .. }
        | Operation::EmitRestriction { .. }
        | Operation::If { .. }
        | Operation::ForEach { .. }
        | Operation::Simultaneous { .. }
        | Operation::Return
        | Operation::Fail { .. } => false,
    }
}

/// One change of targets and then draws, life changes and counter changes,
/// which ask nothing. The engine commits them all when the answer is there, so
/// it evaluates none of them again at the question (rules 115.7 and 608.2c).
/// An effect before the change would have to be done at the question, so it
/// is not admitted. Work is linear in the program.
#[must_use]
pub fn beside_retarget(program: &Program) -> bool {
    let mut retargets = 0_usize;
    program.operations.iter().all(|operation| {
        if let Operation::ApplyAction { kind, .. } = operation {
            retargets += usize::from(*kind == ActionKind::RetargetStackObject);
            *kind == ActionKind::RetargetStackObject
        } else {
            read_only(operation)
                || matches!(operation, Operation::Return)
                || retargets == 1
                    && matches!(
                        operation,
                        Operation::ProposeEvent {
                            kind: ProposalKind::Draw
                                | ProposalKind::LifeChange
                                | ProposalKind::CounterChange,
                            ..
                        }
                    )
        }
    }) && retargets == 1
}

/// A loop that holds only reads, such as the count of the players who pass
/// a test. A rebuild in front of a pending choice runs it to its end.
#[must_use]
pub fn reading_loop(operation: &Operation) -> bool {
    matches!(operation, Operation::ForEach { operations, .. }
        if operations.iter().all(reads_only))
}

/// A read, or a loop or branch of a counting loop that holds only reads.
fn reads_only(operation: &Operation) -> bool {
    if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        then_operations.iter().all(reads_only) && else_operations.iter().all(reads_only)
    } else {
        read_only(operation) || reading_loop(operation)
    }
}

/// An effect with no result register and no decision of its own. Its
/// committed mutation is already part of the state that a rebuild starts from.
#[must_use]
pub fn committed(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange
                | ProposalKind::CounterChange
                | ProposalKind::TapState
                | ProposalKind::Draw
                | ProposalKind::Damage,
            ..
        } | Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect
                | ActionKind::SetObjectTapped
                | ActionKind::ShuffleGraveyard
                | ActionKind::InspectLibraryTop,
            continuation_slot: None,
            ..
        }
    )
}

/// One inner block of an instruction: a branch of a conditional instruction,
/// or the block that a loop runs for each player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChoiceBranch {
    Then,
    Else,
    Each,
}

/// The place of an instruction in the root block, or in an inner block of it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChoicePosition {
    /// The instruction and the kind of block that hold each inner block.
    pub branches: Vec<(usize, ChoiceBranch)>,
    /// The index in the innermost block.
    pub at: usize,
}

impl ChoicePosition {
    #[must_use]
    pub const fn root(at: usize) -> Self {
        Self {
            branches: Vec::new(),
            at,
        }
    }

    /// The blocks that hold the instruction, from the root to its own block.
    #[must_use]
    pub fn blocks<'a>(&self, program: &'a Program) -> Option<Vec<&'a [Operation]>> {
        let mut blocks = vec![program.operations.as_slice()];
        for (index, branch) in &self.branches {
            let operation = blocks.last()?.get(*index)?;
            let inner = match branch {
                ChoiceBranch::Each => each::body(operation)?.1,
                ChoiceBranch::Then | ChoiceBranch::Else => {
                    let Operation::If {
                        then_operations,
                        else_operations,
                        ..
                    } = operation
                    else {
                        return None;
                    };
                    if *branch == ChoiceBranch::Then {
                        then_operations
                    } else {
                        else_operations
                    }
                }
            };
            blocks.push(inner);
        }
        Some(blocks)
    }

    /// Whether the resolution passes this instruction before it reaches
    /// `later`, in a block that holds both.
    #[must_use]
    pub fn leads_to(&self, later: &Self) -> bool {
        later.branches.starts_with(&self.branches)
            && self.at
                < later
                    .branches
                    .get(self.branches.len())
                    .map_or(later.at, |(index, _)| *index)
    }

    /// Every instruction of `operations` that `wanted` selects, in the root
    /// block and in branches. The result is `None` if another kind of block
    /// holds one.
    #[must_use]
    pub fn find(
        operations: &[Operation],
        wanted: &impl Fn(&Operation) -> bool,
    ) -> Option<Vec<Self>> {
        let mut found = Vec::new();
        collect(operations, wanted, false, &mut Vec::new(), &mut found).then_some(found)
    }
}

/// With `loops`, one loop over players can hold a wanted instruction.
fn collect(
    operations: &[Operation],
    wanted: &impl Fn(&Operation) -> bool,
    loops: bool,
    branches: &mut Vec<(usize, ChoiceBranch)>,
    found: &mut Vec<ChoicePosition>,
) -> bool {
    operations.iter().enumerate().all(|(at, operation)| {
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            return [
                (ChoiceBranch::Then, then_operations),
                (ChoiceBranch::Else, else_operations),
            ]
            .into_iter()
            .all(|(branch, block)| {
                branches.push((at, branch));
                let only_branches = collect(block, wanted, loops, branches, found);
                branches.pop();
                only_branches
            });
        }
        if wanted(operation) {
            found.push(ChoicePosition {
                branches: branches.clone(),
                at,
            });
            return true;
        }
        if loops
            && let Some((_, block)) = each::body(operation)
            && holds(operation, wanted)
        {
            branches.push((at, ChoiceBranch::Each));
            let one_level = collect(block, wanted, false, branches, found);
            branches.pop();
            return one_level;
        }
        !holds(operation, wanted)
    })
}

/// Whether a nested block of the operation holds a wanted operation.
fn holds(operation: &Operation, wanted: &impl Fn(&Operation) -> bool) -> bool {
    blocks(operation).into_iter().any(|block| {
        block
            .iter()
            .any(|inner| wanted(inner) || holds(inner, wanted))
    })
}

/// How a rebuild reaches a choice that follows completed effects.
///
/// Each earlier effect is already part of the state, so the rebuild skips it
/// with everything that only it reads (rule 608.2c). The operations that
/// compute a value for the choice, or for an instruction after it, are
/// evaluated again. A value that this state no longer gives is kept in the
/// record of the pause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedChoice {
    /// A cast offered on a private guess must re-prove the branch from
    /// the selected card and the public answer in each recipient root.
    pub guess_guard: Option<(Register, Register)>,
    /// The operations to evaluate again in each block of the position, in
    /// program order.
    pub replay: Vec<Vec<usize>>,
    /// The registers that the choice and the later instructions read.
    pub live: BTreeSet<u16>,
    /// The registers of `live` that an instruction after the choice reads.
    pub later: BTreeSet<u16>,
    /// The earlier answers that the choice or a later instruction reads, in
    /// program order. The rebuild takes them from the record of the pause.
    pub answers: Vec<StagedAnswer>,
    /// The earlier object choices that the choice or a later instruction
    /// reads, in program order. The rebuild takes their objects from the
    /// record of the pause.
    pub selections: Vec<StagedSelection>,
    /// The registers whose values the state no longer gives: a read that an
    /// earlier effect changed (rule 608.2h), or the result of an effect. The
    /// record of the pause holds them, in register order.
    pub kept: Vec<Register>,
    /// The captures of a completed instruction that the state does not give:
    /// those of a discard or die roll that a later instruction reads, what
    /// completed visits gathered, then the arrivals of each result-bearing
    /// move when a later effect takes every captured value. The record of the
    /// pause holds them after `kept`.
    pub kept_captures: Vec<u16>,
    /// The live targets. The resolution validated them before the choice.
    pub targets: BTreeSet<u16>,
    /// Whether a later instruction takes the values that the program captured.
    pub captures: bool,
    /// The captures that the waiting instruction writes. A value that an
    /// earlier instruction left in one of them is dead at the pause.
    pub overwritten: &'static [CaptureSpec],
}

/// The register of an earlier answer, and the kind of its decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StagedAnswer {
    pub register: Register,
    pub kind: DecisionKind,
}

/// The register that holds the objects of an earlier choice, and the capture
/// that the choice wrote them to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StagedSelection {
    pub register: Register,
    pub capture: u16,
}

/// The earlier object choice that an operation reads: a load of the capture
/// that a waiting action before it wrote.
fn selection(before: &[(usize, usize, &Operation)], order: usize) -> Option<StagedSelection> {
    let Operation::LoadCapture {
        out,
        capture_tag: capture @ (SELECTED_OBJECTS_CAPTURE | UNSELECTED_OBJECTS_CAPTURE),
    } = before[order].2
    else {
        return None;
    };
    before[..order]
        .iter()
        .any(|(_, _, operation)| {
            written_captures(operation)
                .iter()
                .any(|written| written.tag == *capture)
        })
        .then_some(StagedSelection {
            register: *out,
            capture: *capture,
        })
}

/// Decode the position of a choice in `program`. The result is `None` if the
/// choice or a later instruction needs a value that the state after the
/// earlier effects does not give. A draw is such a position too, because a
/// replacement can offer a choice (rule 616.1).
///
/// The position itself proves the condition of each branch that holds it.
#[must_use]
pub fn staged_choice(program: &Program, position: &ChoicePosition) -> Option<StagedChoice> {
    rebuild(program, position, Pause::Choice).ok()
}

/// Every proposal of the program, in order, and every effect that a permanent
/// has as it enters. A permanent that a proposal puts onto the battlefield can
/// ask a question (rule 614.12a). The result is `None` as for
/// `waiting_positions`.
#[must_use]
pub fn entry_positions(program: &Program) -> Option<Vec<ChoicePosition>> {
    let mut found = Vec::new();
    collect(
        &program.operations,
        &enters,
        true,
        &mut Vec::new(),
        &mut found,
    )
    .then_some(found)
}

/// The number in `positions` at which the entry of proposal `wait` begins. The
/// effects that the permanent has as it enters stand before its proposal and
/// are one step with it (rule 611.2e). They are not completed effects.
#[must_use]
pub fn entry_start(program: &Program, positions: &[ChoicePosition], wait: usize) -> Option<usize> {
    let mut start = wait;
    while let Some(earlier) = start.checked_sub(1) {
        let (effect, later) = (positions.get(earlier)?, positions.get(start)?);
        let block = *effect.blocks(program)?.last()?;
        let joined = effect.branches == later.branches
            && block.get(effect.at).is_some_and(arrival_effect)
            && block
                .get(effect.at + 1..later.at)
                .is_some_and(|between| between.iter().all(read_only));
        if !joined {
            break;
        }
        start = earlier;
    }
    Some(start)
}

/// `staged_choice` for a position in `entry_positions`. The result is also
/// `None` if each earlier instruction only reads the state, because a rebuild
/// from the start reaches such a proposal.
#[must_use]
pub fn staged_entry(program: &Program, position: &ChoicePosition) -> Option<StagedChoice> {
    let split = split(program, position)?;
    if split
        .before
        .iter()
        .all(|(_, _, operation)| read_only(operation) || holds_only_reads(operation))
    {
        return None;
    }
    rebuild(program, position, Pause::Entry).ok()
}

/// What the resolution waits for at a position.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pause {
    /// A choice of the instruction itself.
    Choice,
    /// A question about a permanent that the instruction puts onto the
    /// battlefield.
    Entry,
    /// A question that comes before the instruction does anything.
    Act,
}

impl Pause {
    fn holds(self, operation: &Operation) -> bool {
        match self {
            Self::Choice => waits(operation),
            Self::Entry => enters(operation),
            Self::Act => act::acts(operation),
        }
    }
}

/// Whether the instruction makes an effect that a permanent has as it enters
/// (rule 611.2e).
const fn arrival_effect(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::EntryContinuousEffect,
            ..
        }
    )
}

/// Whether an entry begins at this instruction.
fn enters(operation: &Operation) -> bool {
    arrival_effect(operation) || proposes(operation) || enters_attacking(operation)
}

/// A move that puts a permanent onto the battlefield attacking. Its
/// controller chooses the defender when there are several (rule 508.4).
fn enters_attacking(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::PutAttackingWithChoice,
            ..
        }
    )
}

/// Whether the resolution proposes an event at this instruction. A group of
/// simultaneous events is one proposal (rule 608.2e).
fn proposes(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ProposeEvent { .. } | Operation::ProposeEventWithResult { .. }
    ) || matches!(operation, Operation::Simultaneous { operations, .. }
        if operations.iter().any(|inner| proposes(inner) || holds(inner, &proposes)))
}

/// Whether every instruction in each block of the operation only reads.
fn holds_only_reads(operation: &Operation) -> bool {
    let blocks = blocks(operation);
    !blocks.is_empty()
        && blocks.into_iter().all(|block| {
            block
                .iter()
                .all(|inner| read_only(inner) || holds_only_reads(inner))
        })
}

/// Refuse an instruction that does not wait in this way, and completed
/// instructions that a rebuild cannot start past.
fn waits_here(
    choice: &Operation,
    before: &[(usize, usize, &Operation)],
    pause: Pause,
) -> Result<(), StagedGap> {
    if !pause.holds(choice)
        || pause == Pause::Choice && !crate::register_flow::blocks(choice).is_empty()
    {
        return Err(StagedGap::Position);
    }
    if !before.iter().all(|(_, _, operation)| finishes(operation)) {
        return Err(StagedGap::Stop);
    }
    if restarts_from_the_start(choice)
        && !before.iter().all(|(_, _, operation)| read_only(operation))
    {
        return Err(StagedGap::Position);
    }
    Ok(())
}

/// A computed count belongs to the entire instruction. The input register
/// holds its original value and the capture holds its value after replacement.
/// Neither may be read again from the state after an earlier choice.
#[must_use]
pub fn proliferation_count(program: &Program, position: &ChoicePosition) -> Option<Register> {
    let blocks = position.blocks(program)?;
    let block = blocks.last()?;
    let Operation::ApplyAction {
        kind: ActionKind::Proliferate,
        inputs,
        ..
    } = block.get(position.at)?
    else {
        return None;
    };
    let [_, count] = inputs.as_slice() else {
        return None;
    };
    matches!(
        block.get(position.at.checked_sub(1)?),
        Some(Operation::Capture {
            capture_tag: crate::PROLIFERATE_TOTAL_CAPTURE,
            value,
        }) if value == count
    )
    .then_some(*count)
}

/// Whether the state at a later pause does not give the value of this
/// completed operation again.
fn gives_another_value(
    program: &Program,
    before: &[(usize, usize, &Operation)],
    order: usize,
    choice: &Operation,
    last_change: Option<usize>,
) -> bool {
    let (_, _, operation) = before[order];
    !read_only(operation)
            // A card that the offer played has left the library, so the top
            // cards are other cards at the next pause (rule 608.2g).
            || offers_plays(choice) && reads_library_top(operation)
            || reads_state(operation)
                && last_change.is_some_and(|last| order < last)
                && !(reads_same_player(program, operation)
                    && before[order + 1..]
                        .iter()
                        .all(|(_, _, later)| keeps_controllers(later)))
            // A total that was read before a completed instruction: the
            // state after it holds what that instruction added.
            || matches!(operation, Operation::LoadCapture { capture_tag, .. }
                if running_total(*capture_tag)
                    && last_change.is_some_and(|last| order < last))
            // The capture holds only the latest batch of sacrifices.
            || matches!(operation, Operation::LoadCapture { capture_tag, .. }
                if *capture_tag == crate::SACRIFICED_OBJECTS_CAPTURE
                    && before[order + 1..]
                        .iter()
                        .any(|(_, _, later)| within(later, &each::sacrifices_batch)))
            // The state after a die roll does not hold its result.
            || matches!(
                operation,
                Operation::LoadCapture { capture_tag, .. } if die_capture(*capture_tag)
            )
            // A completed move wrote its arrivals to a capture that the
            // state after it does not hold.
            || matches!(operation, Operation::LoadCapture { capture_tag, .. }
                if before[..order]
                    .iter()
                    .any(|(_, _, earlier)| wrote_arrivals(earlier, *capture_tag)))
            // An earlier selection gives its objects in a capture that the
            // state after it does not hold.
            || matches!(operation, Operation::LoadCapture { .. })
                && before.iter().any(|(_, _, operation)| {
                    suspends(operation) && matches!(operation, Operation::ApplyAction { .. })
                })
            // The record holds what the finished visits gathered.
            || matches!(
                operation,
                Operation::LoadCapture { capture_tag, .. } if gathered_capture(*capture_tag)
                    && !matches!(*capture_tag,
                        crate::GATHERED_CREATURE_TYPES_CAPTURE | crate::GATHERED_COLORS_CAPTURE)
            )
}

/// The branch condition and the cards of a guess among mana values whose
/// options an offered play reads.
fn guess_options(
    program: &Program,
    position: &ChoicePosition,
    before: &[(usize, usize, &Operation)],
    choice: &Operation,
) -> Result<Option<(Register, Register)>, StagedGap> {
    let mut guess_guard = None;
    if offers_plays(choice) {
        for (level, _, operation) in before {
            if let Operation::Select {
                selector: SelectorKind::ManaValueGuessOptions,
                inputs,
                ..
            } = operation
            {
                let [_, cards, _] = inputs.as_slice() else {
                    return Err(StagedGap::ChoiceShape);
                };
                let Some((index, ChoiceBranch::Then)) = position.branches.get(*level) else {
                    return Err(StagedGap::Position);
                };
                let blocks = position.blocks(program).ok_or(StagedGap::Position)?;
                let Some(Operation::If { condition, .. }) = blocks[*level].get(*index) else {
                    return Err(StagedGap::Position);
                };
                if guess_guard.replace((*condition, *cards)).is_some() {
                    return Err(StagedGap::Position);
                }
            }
        }
    }
    Ok(guess_guard)
}

/// `staged_choice` with the condition that refuses the position.
fn rebuild(
    program: &Program,
    position: &ChoicePosition,
    pause: Pause,
) -> Result<StagedChoice, StagedGap> {
    let Split {
        levels,
        before,
        remaining,
        each,
    } = split(program, position).ok_or(StagedGap::Position)?;
    let visits = each.as_ref().map(|each| each.order);
    if let Some(each) = &each
        && !each::captures_stay_inside(each, &remaining)
    {
        return Err(StagedGap::CompletedCapture);
    }
    let choice = remaining.first().ok_or(StagedGap::Position)?;
    waits_here(choice, &before, pause)?;
    // A later effect takes every captured value, so the rebuild captures
    // them again. It cannot repeat a capture in a completed block, or one
    // that holds the result of a completed instruction. The record of the
    // pause holds the result of a die roll.
    // The next pass of a repeated process takes every capture of this one.
    let repeats = program
        .operations
        .iter()
        .any(|operation| within(operation, &restarts));
    let retained = repeats || remaining[1..].iter().any(takes_captures);
    let overwritten = written_captures(choice);
    // The rebuild cannot run a completed operation again, so the record of
    // the pause also holds what such an operation captured.
    let unrepeated = retained
        && (repeats
            || before.iter().enumerate().any(|(order, (_, _, operation))| {
                // `captures_stay_inside` has the rule of the finished visits.
                visits != Some(order)
                    && (captures(operation) && !matches!(operation, Operation::Capture { .. })
                        || loads_result(operation, overwritten)
                            && selection(&before, order).is_none())
            }));
    let mut kept_captures = kept_captures(&before, &remaining, retained)
        .ok_or(StagedGap::DiscardRecord)?
        .to_vec();
    kept_captures.extend(each::gathered_records(&before, &remaining, retained));
    // A capture that nothing reads later stays out of the record: it can name
    // cards that the player who rebuilds the pause cannot see. A load that the
    // rebuild repeats is such a reader too, and `loaded_again` has its rule.
    let loaded = each::loaded_later(program, &before, &remaining, retained);
    for tag in loaded {
        if !kept_captures.contains(&tag) {
            kept_captures.push(tag);
        }
    }
    if retained {
        dice_captures(program, &before, &mut kept_captures);
        for (_, _, operation) in &before {
            arrival_captures(operation, &program.captures, &mut kept_captures);
        }
    }
    let frozen = if matches!(
        choice,
        Operation::ApplyAction {
            kind: ActionKind::Proliferate,
            ..
        }
    ) {
        proliferation_count(program, position)
    } else {
        None
    };
    if frozen.is_some() {
        kept_captures.push(crate::PROLIFERATE_TOTAL_CAPTURE);
    }
    // The number of passes that are done bounds a repeated process.
    if repeats {
        kept_captures.push(REPEAT_COUNT_CAPTURE);
    }
    if unrepeated {
        completed_captures(program, &before, repeats, overwritten, &mut kept_captures)
            .ok_or(StagedGap::CompletedCapture)?;
    }
    let live = live_at_start(&remaining);
    let last_change = before
        .iter()
        .rposition(|(_, _, operation)| changes_reads(operation));
    let mut replay = vec![BTreeSet::new(); levels];
    let mut targets = BTreeSet::new();
    let mut recorded = BTreeSet::new();
    let mut chosen = BTreeSet::new();
    let mut kept = BTreeMap::new();
    let mut needed = live.values().copied().collect::<Vec<_>>();
    let guess_guard = guess_options(program, position, &before, choice)?;
    needed.extend(guess_guard.map(|(condition, _)| condition));
    if retained {
        for (level, index, operation) in &before {
            if let Operation::Capture { capture_tag, value } = operation
                && !gathered_capture(*capture_tag)
            {
                replay[*level].insert(*index);
                needed.push(*value);
            }
        }
    }
    if retained {
        // A later effect takes every captured value, so the latest choice
        // under each tag must be in the record.
        for tag in [SELECTED_OBJECTS_CAPTURE, UNSELECTED_OBJECTS_CAPTURE] {
            needed.extend(
                (0..before.len())
                    .rev()
                    .filter_map(|order| selection(&before, order))
                    .find(|earlier| {
                        earlier.capture == tag
                            && overwritten.iter().all(|capture| capture.tag != tag)
                    })
                    .map(|earlier| earlier.register),
            );
        }
    }
    while let Some(register) = needed.pop() {
        if each.as_ref().is_some_and(|each| each.item == register) {
            continue;
        }
        if program.parameters.contains(&register) {
            if definitions(&program.operations, register.index) != 0
                || register.value_type == ValueType::TargetSet
            {
                return Err(StagedGap::Parameter);
            }
            // A reference that the program never validates is not an
            // announced target. The resolution reads it as it is (rule
            // 113.7a), and so does the rebuild.
            if register.value_type == ValueType::Target {
                let validates = |operation: &Operation| matches!(operation, Operation::ValidateTarget { target, .. } if *target == register);
                if before.iter().any(|(_, _, operation)| validates(operation)) {
                    targets.insert(register.index);
                } else if program
                    .operations
                    .iter()
                    .any(|operation| within(operation, &validates))
                {
                    return Err(StagedGap::LaterTarget);
                }
            }
            continue;
        }
        if before
            .iter()
            .find(|(_, _, operation)| defines(operation) == Some(register))
            .is_some_and(|(_, _, operation)| answer(operation).is_some())
            && definitions(&program.operations, register.index) == 1
        {
            recorded.insert(register.index);
            continue;
        }
        if before
            .iter()
            .position(|(_, _, operation)| defines(operation) == Some(register))
            .is_some_and(|order| selection(&before, order).is_some())
            && definitions(&program.operations, register.index) == 1
        {
            chosen.insert(register.index);
            continue;
        }
        let total = definitions(&program.operations, register.index);
        let early = before
            .iter()
            .map(|(_, _, operation)| definitions(std::slice::from_ref(*operation), register.index))
            .sum::<usize>();
        // A count over players writes its total once for each of them. All
        // of that is done at the pause, so the record holds the total.
        if total > 1 && early == total && public_total(&before, register) {
            recordable(&before, register)?;
            kept.insert(register.index, register);
            continue;
        }
        // With one definition before the pause, the later ones run again
        // from the value that it gives.
        if total != 1 && early != 1 {
            return Err(StagedGap::Definition);
        }
        // An earlier choice stores its answer in one of its operands.
        if before
            .iter()
            .enumerate()
            .any(|(order, (_, _, operation))| visits != Some(order) && answers(operation, register))
        {
            return Err(StagedGap::ChoiceOperand);
        }
        let order = before
            .iter()
            .position(|(_, _, operation)| defines(operation) == Some(register))
            .ok_or(StagedGap::BlockValue)?;
        let (level, index, operation) = before[order];
        // The state after the effects does not give this value again.
        if frozen == Some(register)
            || gives_another_value(program, &before, order, choice, last_change)
        {
            // "Its controller" is the player at the later instruction, so a
            // player from before a change of control is not that player
            // (rule 608.2h).
            // The controller of a permanent that has left is the last one
            // that it had, so only the operations up to the removal matter.
            let gave_away = reads_controller(operation)
                && !before[order + 1..]
                    .iter()
                    .take_while(|(_, _, later)| !removes_read_target(operation, later))
                    .all(|(_, _, later)| keeps_controllers(later));
            // An entry question reports a resolution that the engine already
            // runs with that player, so its rebuild takes the same one.
            if gave_away && pause == Pause::Choice {
                return Err(StagedGap::ChangedController);
            }
            recordable(&before, register)?;
            kept.insert(register.index, register);
            continue;
        }
        if replay[level].insert(index) {
            needed.extend(reads(operation));
        }
    }
    // A load that runs again reads its value from the record.
    for tag in each::loaded_again(program, &before, &replay) {
        if !kept_captures.contains(&tag) {
            kept_captures.push(tag);
        }
    }
    Ok(StagedChoice {
        guess_guard,
        replay: replay
            .into_iter()
            .map(|block| block.into_iter().collect())
            .collect(),
        live: live.into_keys().collect(),
        later: live_at_start(&remaining[1..]).into_keys().collect(),
        answers: before
            .iter()
            .filter_map(|(_, _, operation)| answer(operation))
            .filter(|answer| recorded.contains(&answer.register.index))
            .collect(),
        selections: (0..before.len())
            .filter_map(|order| selection(&before, order))
            .filter(|earlier| chosen.contains(&earlier.register.index))
            .collect(),
        kept: kept.into_values().collect(),
        kept_captures,
        targets,
        captures: retained,
        overwritten,
    })
}

/// Several dice keep their lowest result beside their total, when the
/// program reads it.
fn dice_captures(program: &Program, before: &[(usize, usize, &Operation)], kept: &mut Vec<u16>) {
    if before
        .iter()
        .any(|(_, _, operation)| within(operation, &rolls_several_dice))
    {
        kept.extend(
            program
                .captures
                .iter()
                .map(|capture| capture.tag)
                .filter(|tag| die_capture(*tag)),
        );
    }
}

/// A total that completed instructions of the resolution add to.
fn running_total(tag: u16) -> bool {
    crate::performed_total_capture(tag)
        || tag == DISCARDED_COUNT_CAPTURE
        || tag == DISCARDED_CARDS_CAPTURE
}

/// A number of a die roll that only its capture holds.
fn die_capture(tag: u16) -> bool {
    tag == DIE_RESULT_CAPTURE
        || tag == crate::DIE_LOW_CAPTURE
        || crate::DIE_FACE_CAPTURES.contains(&tag)
}

/// Whether a total that several operations write can go in the record. A
/// total that a filter gives is safe only when every operation that feeds it
/// is one that each player sees in the same way.
fn public_total(before: &[(usize, usize, &Operation)], register: Register) -> bool {
    let writes = |(_, _, operation): &(usize, usize, &Operation)| {
        definitions(std::slice::from_ref(*operation), register.index) != 0
    };
    if !before
        .iter()
        .any(|entry| writes(entry) && within(entry.2, &filters))
    {
        return true;
    }
    let mut completed = Vec::new();
    for (_, _, operation) in before {
        with_inner(operation, &mut completed);
    }
    let gives = |operation: &Operation, sources: &BTreeMap<u16, Register>| {
        sources
            .keys()
            .any(|index| definitions(std::slice::from_ref(operation), *index) != 0)
    };
    // A block that writes a source also feeds it by its condition or by its
    // collection. A loop can read what a later operation of its body writes,
    // so the walk repeats until it adds nothing.
    let mut sources = BTreeMap::from([(register.index, register)]);
    loop {
        let known = sources.len();
        for operation in completed.iter().rev() {
            let container = !blocks(operation).is_empty();
            if gives(operation, &sources)
                && (container
                    || defines(operation).is_some_and(|out| sources.contains_key(&out.index)))
            {
                sources.extend(reads(operation).into_iter().map(|read| (read.index, read)));
            }
        }
        if sources.len() == known {
            break;
        }
    }
    completed
        .iter()
        .all(|operation| !gives(operation, &sources) || public_source(operation))
        // An operand of the program or the player of a loop has no operation
        // that gives it. A player and a number are announced to everyone,
        // while an object or a set can name a card that a player hides.
        && sources.values().all(|source| {
            completed
                .iter()
                .any(|operation| defines(operation) == Some(*source))
                || matches!(source.value_type, ValueType::Player | ValueType::Int)
        })
}

fn with_inner<'a>(operation: &'a Operation, found: &mut Vec<&'a Operation>) {
    found.push(operation);
    for block in blocks(operation) {
        for inner in block {
            with_inner(inner, found);
        }
    }
}

/// Whether each player sees what this operation gives in the same way, when
/// each input of it is public. Each operation has its own arm, so that a new
/// operation needs a decision here.
#[deny(clippy::wildcard_enum_match_arm)]
fn public_source(operation: &Operation) -> bool {
    match operation {
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::ConstSubtype { .. }
        | Operation::AsObjectSet { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::IntegerFunction { .. }
        | Operation::SelectMatching { .. }
        | Operation::AggregateObjects { .. }
        // The operations of a block have their own arms.
        | Operation::If { .. }
        | Operation::ForEach { .. } => true,
        Operation::ResolveRegion { kind, .. } => *kind == RegionKind::Battlefield,
        Operation::Select { selector, .. } => matches!(
            selector,
            SelectorKind::ObjectsInRegion | SelectorKind::PlayersInTurnOrder
        ),
        Operation::Query { kind, .. } => *kind == QueryKind::ObjectSetSize,
        // The permanents that were destroyed were on the battlefield.
        Operation::ProposeEventWithResult { kind, .. } => *kind == ProposalKind::DestroyObjects,
        Operation::LoadCapture { .. }
        | Operation::SelectEntering { .. }
        | Operation::CountMoves { .. }
        | Operation::ValidateTarget { .. }
        | Operation::CalculateCost { .. }
        | Operation::PayCost { .. }
        | Operation::Choose { .. }
        | Operation::ChooseOutsideCard { .. }
        | Operation::Capture { .. }
        | Operation::AsTarget { .. }
        | Operation::ProposeEvent { .. }
        | Operation::ProposeZoneMoveThen { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::NativeCall { .. }
        | Operation::ApplyAction { .. }
        | Operation::EmitContribution { .. }
        | Operation::EmitSpellCostAdjustment { .. }
        | Operation::ChangeSpell { .. }
        | Operation::EmitPlayPermission { .. }
        | Operation::EmitProtection { .. }
        | Operation::EmitProhibition { .. }
        | Operation::EmitGraveyardExile { .. }
        | Operation::EmitDamageRule { .. }
        | Operation::EmitRestriction { .. }
        | Operation::Simultaneous { .. }
        | Operation::Return
        | Operation::Fail { .. } => false,
    }
}

/// A test of each member of a set, which can read a hidden zone.
fn filters(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::SelectMatching { .. } | Operation::AggregateObjects { .. }
    )
}

/// Whether the operation is a move that writes its arrivals to the capture.
fn wrote_arrivals(operation: &Operation, tag: u16) -> bool {
    matches!(operation, Operation::ProposeEventWithResult { out, .. }
        if crate::zone_move_arrivals_capture(*out).is_some_and(|capture| capture.tag == tag))
        || matches!(operation, Operation::ProposeEventWithResult {
            out,
            kind: ProposalKind::ZoneMove | ProposalKind::DestroyObjects,
            ..
        } if graveyard_departures_capture(*out).is_some_and(|capture| capture.tag == tag))
        || blocks(operation)
            .into_iter()
            .any(|block| block.iter().any(|inner| wrote_arrivals(inner, tag)))
}

/// The captures of a completed instruction that a later one reads and that
/// the state does not hold. A later effect that takes every captured value
/// reads the die roll too, so `retained` keeps it. The result is `None` if
/// the record cannot give them: no discard wrote its record yet, or a later
/// discard adds to an earlier record.
fn kept_captures(
    before: &[(usize, usize, &Operation)],
    remaining: &[Operation],
    retained: bool,
) -> Option<&'static [u16]> {
    let completed = |wanted: fn(&Operation) -> bool| {
        before
            .iter()
            .any(|(_, _, operation)| within(operation, &wanted))
    };
    let later = |wanted: fn(&Operation) -> bool| {
        remaining.iter().any(|operation| within(operation, &wanted))
    };
    let die = (retained || later(reads_die)) && completed(rolls_die);
    if !later(reads_discards) {
        return Some(if die { &[DIE_RESULT_CAPTURE] } else { &[] });
    }
    let mut modes = BTreeSet::new();
    for operation in before.iter().map(|(_, _, operation)| *operation) {
        discard_modes(operation, &mut modes);
    }
    for operation in remaining {
        discard_modes(operation, &mut modes);
    }
    // A payment discards by a set move in the discard mode, and a joint
    // choice by one proposal for each chosen card.
    let discarding = |operation: &Operation| {
        discards(operation)
            || matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::Discard,
                    ..
                } | Operation::ProposeEventWithResult {
                    kind: ProposalKind::Discard,
                    ..
                }
            )
            || matches!(operation,
                Operation::ApplyAction { kind: ActionKind::ObjectSetZoneChange, inputs, .. }
                    if inputs.get(1).is_some_and(|mode| modes.contains(&mode.index)))
    };
    let done = before
        .iter()
        .any(|(_, _, operation)| within(operation, &discarding));
    let pending = remaining
        .iter()
        .any(|operation| within(operation, &discarding));
    match (done, pending) {
        (false, true) => Some(if die { &[DIE_RESULT_CAPTURE] } else { &[] }),
        (true, false) if !die => Some(&[DISCARDED_CARDS_CAPTURE, DISCARDED_COUNT_CAPTURE]),
        (true, true | false) | (false, false) => None,
    }
}

/// The captures that hold the arrivals of the result-bearing moves in the
/// operation and in its blocks (rule 400.7). The move is complete, so the
/// rebuild cannot bind them again. The work is linear in the operation.
fn arrival_captures(operation: &Operation, declared: &[CaptureSpec], tags: &mut Vec<u16>) {
    if let Operation::ProposeEventWithResult {
        out,
        kind: ProposalKind::ZoneMove,
        ..
    } = operation
        && let Some(capture) = zone_move_arrivals_capture(*out)
    {
        tags.push(capture.tag);
    }
    if let Operation::ProposeEventWithResult {
        out,
        kind: ProposalKind::ZoneMove | ProposalKind::DestroyObjects,
        ..
    } = operation
        && let Some(capture) = graveyard_departures_capture(*out)
        && declared.contains(&capture)
    {
        tags.push(capture.tag);
    }
    for block in blocks(operation) {
        for inner in block {
            arrival_captures(inner, declared, tags);
        }
    }
}

/// Add to the record each capture that completed operations can have written:
/// the result captures of the program, and what the completed blocks write.
/// A capture that none wrote is absent in the record. The result is `None` if
/// the record cannot hold the value of one. The work is linear in the program.
fn completed_captures(
    program: &Program,
    before: &[(usize, usize, &Operation)],
    repeats: bool,
    overwritten: &[CaptureSpec],
    tags: &mut Vec<u16>,
) -> Option<()> {
    let declared = program
        .captures
        .iter()
        .map(|capture| (capture.tag, capture.value_type))
        .collect::<BTreeMap<_, _>>();
    let mut written = declared
        .keys()
        .copied()
        // `gathered_records` has the rule of the gathered sets.
        .filter(|tag| {
            *tag >= FIRST_RESULT_CAPTURE && *tag != DIE_RESULT_CAPTURE && !gathered_capture(*tag)
        })
        .collect::<BTreeSet<_>>();
    for (_, _, operation) in before {
        for block in blocks(operation) {
            each::written(block, &mut written);
        }
    }
    // An earlier pass of a repeated process ran every instruction.
    if repeats {
        each::written(&program.operations, &mut written);
    }
    for capture in overwritten {
        written.remove(&capture.tag);
    }
    for tag in &*tags {
        written.remove(tag);
    }
    for tag in written {
        if !matches!(
            declared.get(&tag)?,
            ValueType::Bool
                | ValueType::Int
                | ValueType::Player
                | ValueType::PlayerSet
                | ValueType::Object
                | ValueType::ObjectSet
                // The record holds the object or the player of a locked
                // target.
                | ValueType::Target
        ) {
            return None;
        }
        tags.push(tag);
    }
    Some(())
}

const fn restarts(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::RepeatProcess | ActionKind::RepeatProcessCapped,
            ..
        }
    )
}

const fn reads_die(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::LoadCapture {
            capture_tag: DIE_RESULT_CAPTURE,
            ..
        }
    )
}

const fn rolls_die(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::RollDie
                | ActionKind::RollKeepHighest
                | ActionKind::FlipCoins
                | ActionKind::FlipCalledCoins
                | ActionKind::FlipUntilLoss,
            ..
        }
    )
}

const fn rolls_several_dice(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::RollDice,
            ..
        }
    )
}

/// Whether the record of a pause can hold the value and show it to the player
/// who decides. An object that this player may not see only counts, so object
/// values are safe. A number that a filter took from a hand or a library can
/// tell what the zone holds, so the record must not have it. The work is
/// linear in the completed operations for each value.
fn recordable(before: &[(usize, usize, &Operation)], register: Register) -> Result<(), StagedGap> {
    match register.value_type {
        // A target is public, and a damage result names what was dealt
        // damage. An object that the viewer may not see hides the record.
        ValueType::Object
        | ValueType::ObjectSet
        | ValueType::Target
        | ValueType::TargetSet
        | ValueType::DamageResult => Ok(()),
        ValueType::Bool | ValueType::Int | ValueType::Player | ValueType::PlayerSet => {
            let mut sources = BTreeSet::from([register.index]);
            let mut filtered = false;
            let mut hidden = false;
            for (_, _, operation) in before.iter().rev() {
                if !defines(operation).is_some_and(|out| sources.contains(&out.index)) {
                    continue;
                }
                sources.extend(reads(operation).into_iter().map(|input| input.index));
                filtered |= matches!(
                    operation,
                    Operation::SelectMatching { .. }
                        | Operation::SelectEntering { .. }
                        | Operation::AggregateObjects { .. }
                );
                hidden |= matches!(
                    operation,
                    Operation::ResolveRegion {
                        kind: RegionKind::Hand | RegionKind::Library,
                        ..
                    }
                );
            }
            if filtered && hidden {
                return Err(StagedGap::HiddenValue);
            }
            Ok(())
        }
        ValueType::Region
        | ValueType::Definition
        | ValueType::Ability
        | ValueType::Cost
        | ValueType::Payment
        | ValueType::Characteristics
        | ValueType::Duration
        | ValueType::ScheduleBoundary
        | ValueType::EventProposal
        | ValueType::EventSet
        | ValueType::DecisionOptionSet
        | ValueType::Visibility
        | ValueType::Unit
        | ValueType::Subtype
        | ValueType::EntryValueDomain
        | ValueType::VoteDomain
        | ValueType::CapturedRule
        | ValueType::CombatMembership
        | ValueType::CardName
        | ValueType::Color
        | ValueType::BasicLandType
        | ValueType::CounterKind => Err(StagedGap::ValueType),
    }
}

/// The program around one position.
struct Split<'a> {
    /// The number of blocks that hold the position.
    levels: usize,
    /// The completed operations, each with its block and its index there.
    before: Vec<(usize, usize, &'a Operation)>,
    /// The operations that the resolution has still to run, in order. A
    /// loop that holds the position is here again, for its later players.
    remaining: Vec<Operation>,
    each: Option<each::Each<'a>>,
}

fn split<'a>(program: &'a Program, position: &ChoicePosition) -> Option<Split<'a>> {
    let blocks = position.blocks(program)?;
    let next = position.branches.iter().map(|(index, _)| *index);
    let mut before = Vec::new();
    let mut after = Vec::new();
    let mut each = None;
    for (level, (block, next)) in blocks.iter().zip(next.chain([position.at])).enumerate() {
        let (done, rest) = block.split_at_checked(next)?;
        before.extend(
            done.iter()
                .enumerate()
                .map(|(index, operation)| (level, index, operation)),
        );
        if let Some((_, ChoiceBranch::Each)) = position.branches.get(level) {
            let operation = rest.first()?;
            let (item, _) = each::body(operation)?;
            if each.is_some() {
                return None;
            }
            // The finished visits are part of the state.
            each = Some(each::Each {
                order: before.len(),
                item,
                operation,
                after: 0,
            });
            before.push((level, next, operation));
        }
        after.push(rest);
    }
    // The conditional instructions are done. The innermost block runs first.
    let (inner, outer) = after.split_last()?;
    let mut remaining = inner.to_vec();
    for (level, rest) in outer.iter().enumerate().rev() {
        let visited = matches!(position.branches.get(level), Some((_, ChoiceBranch::Each)));
        remaining.extend_from_slice(rest.get(usize::from(!visited)..)?);
        if visited && let Some(each) = &mut each {
            // The loop is the last operation before the instructions after it.
            each.after = remaining.len() - rest.len() + 1;
        }
    }
    Some(Split {
        levels: blocks.len(),
        before,
        remaining,
        each,
    })
}

/// The one value that a completed decision left in its register: a scalar
/// choice, or whether a player paid.
fn answer(operation: &Operation) -> Option<StagedAnswer> {
    if let Operation::Choose { out, kind, .. } = operation {
        return scalar(*kind).then_some(StagedAnswer {
            register: *out,
            // A draw at random leaves the player as a choice does.
            kind: if *kind == DecisionKind::PlayerAtRandom {
                DecisionKind::Player
            } else {
                *kind
            },
        });
    }
    let Operation::PayCost { out, .. } = operation else {
        return None;
    };
    Some(StagedAnswer {
        register: *out,
        kind: DecisionKind::Boolean,
    })
}

/// A read of the controller or owner of the one announced target. The engine
/// answers it from last known information after the target leaves, so a later
/// rebuild finds the same player (rule 608.2h).
fn reads_same_player(program: &Program, operation: &Operation) -> bool {
    let Operation::Query {
        kind: QueryKind::TargetController | QueryKind::Owner,
        inputs,
        ..
    } = operation
    else {
        return false;
    };
    let mut targets = program
        .parameters
        .iter()
        .filter(|register| register.value_type == ValueType::Target);
    matches!(
        (targets.next(), targets.next()),
        (Some(only), None) if inputs.as_slice() == [*only]
    )
}

const fn reads_controller(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::Query {
            kind: QueryKind::Controller | QueryKind::TargetController,
            ..
        }
    )
}

/// Whether each permanent that stays keeps its controller through the
/// operation. A look, a move, a sacrifice, a discard, a counter, a copy of a spell or
/// a new target gives no permanent to another player, so "its controller" from before it is still that player
/// (rule 608.2h).
fn keeps_controllers(operation: &Operation) -> bool {
    if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        return then_operations
            .iter()
            .chain(else_operations)
            .all(keeps_controllers);
    }
    if let Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } =
        operation
    {
        return operations.iter().all(keeps_controllers);
    }
    !changes_state(operation)
        || matches!(
            operation,
            Operation::PayCost { .. }
                | Operation::ChooseOutsideCard { .. }
                | Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange
                        | ProposalKind::CounterChange
                        | ProposalKind::TapState
                        | ProposalKind::Draw
                        | ProposalKind::Damage
                        | ProposalKind::ZoneMove,
                    ..
                }
                | Operation::ProposeEventWithResult {
                    kind: ProposalKind::LifeChange
                        | ProposalKind::CounterChange
                        | ProposalKind::Damage
                        | ProposalKind::ZoneMove
                        | ProposalKind::DestroyObjects,
                    ..
                }
                | Operation::ApplyAction {
                    kind: ActionKind::DestroyObject
                        | ActionKind::DestroyObjects
                        | ActionKind::SacrificeObject
                        | ActionKind::SimultaneousSacrifice
                        | ActionKind::BatchSacrifice
                        | ActionKind::SetObjectTapped
                        | ActionKind::CounterStackObject
                        | ActionKind::CounterStackObjectTo
                        | ActionKind::CounterTargetUnlessControllerPays
                        | ActionKind::CopyStackObject
                        | ActionKind::CopyStackObjectForEach
                        | ActionKind::CopyTargetSpell
                        | ActionKind::RetargetStackObject
                        // A prevention effect changes no controller.
                        | ActionKind::InstallObjectDamagePrevention
                        | ActionKind::DiscardChosen
                        | ActionKind::DiscardRandom
                        | ActionKind::DiscardHand
                        | ActionKind::DrawThenDiscardChosen
                        | ActionKind::TargetHandDiscardByChooser
                        | ActionKind::ObjectSelection
                        | ActionKind::PlayersObjectSelection
                        | ActionKind::Connive
                        | ActionKind::BindLibrarySelection
                        | ActionKind::ShuffleLibrary
                        | ActionKind::ShuffleGraveyard
                        | ActionKind::InspectHand
                        | ActionKind::InspectLibraryTop
                        // Scry and surveil only order library cards or move them
                        // to the graveyard. They leave the target's controller intact.
                        | ActionKind::ReorderRegionTop
                        | ActionKind::ManifestCards,
                    ..
                }
        )
}

/// Whether `later` moves the permanent whose controller `read` asks for.
fn removes_read_target(read: &Operation, later: &Operation) -> bool {
    let Operation::Query {
        kind: QueryKind::TargetController,
        inputs: asked,
        ..
    } = read
    else {
        return false;
    };
    matches!(
        later,
        Operation::ApplyAction {
            kind: ActionKind::PlaceTargetAtLibraryBottom,
            inputs,
            ..
        } if inputs.first() == asked.first()
    )
}

/// The actions that a rebuild can pause at after other effects.
const STAGED_ACTIONS: &[ActionKind] = &[
    // The controller divides the counters while the object resolves.
    ActionKind::DistributeCopiedCounterKinds,
    ActionKind::DistributeCountersAtResolution,
    // The controller of the copies chooses their new targets (707.10c).
    ActionKind::CopyStackObject,
    // Its controller chooses the new targets of a spell (rule 115.7).
    ActionKind::RetargetStackObject,
    ActionKind::ConductBidding,
    // The voters answer inside it (rule 701.38).
    ActionKind::ConductVote,
    // Draw, discard and counter are one owned request sequence (701.50a).
    ActionKind::Connive,
    // The players of a clash answer inside it (rule 701.30).
    ActionKind::Clash,
    ActionKind::SimultaneousSacrifice,
    ActionKind::PlayersObjectSelection,
    ActionKind::ObjectSelection,
    ActionKind::TargetHandDiscardByChooser,
    ActionKind::RevealHandSpellDiscardByChooser,
    ActionKind::DiscardChosen,
    ActionKind::Recruit,
    ActionKind::DrawThenDiscardChosen,
    ActionKind::SearchBasicLandToBattlefield,
    ActionKind::BindLibrarySelection,
    ActionKind::RegionCardSelection,
    ActionKind::ReorderRegionTop,
    ActionKind::Explore,
    ActionKind::LibraryTopChoiceAfterDraw,
    ActionKind::Proliferate,
    ActionKind::Populate,
    // One number for each counter kind of each permanent (rule 608.2d).
    ActionKind::RemoveChosenCounters,
    ActionKind::MoveChosenCounters,
    ActionKind::RemoveChosenCountersOfKind,
    ActionKind::MoveChosenCountersOfKind,
    ActionKind::DistributeMovedCounters,
    ActionKind::VentureIntoDungeon,
    ActionKind::OfferPlays,
    // The found card is offered after the exile is committed (rule 701.57a).
    ActionKind::Discover,
    ActionKind::DiscoverWithResult,
    // The chosen source is held for the effects that follow (rule 609.7).
    // `restarts_from_the_start` limits where it can wait.
    ActionKind::ChooseDamageSource,
];

/// Whether the operation is an offer to play cards, which can pause again
/// after each play.
const fn offers_plays(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::OfferPlays,
            ..
        }
    )
}

const fn reads_library_top(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::Select {
            selector: SelectorKind::TopObjectsInRegion,
            ..
        }
    )
}

/// An action whose pause is rebuilt by running the program from its start,
/// so no earlier instruction can have changed the game.
const fn restarts_from_the_start(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::ChooseDamageSource,
            ..
        }
    )
}

const fn encodes(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::CipherEncode,
            ..
        }
    )
}

/// A decision whose answer is one value without an object.
const fn scalar(kind: DecisionKind) -> bool {
    matches!(
        kind,
        DecisionKind::NameCard
            | DecisionKind::Color
            | DecisionKind::Boolean
            | DecisionKind::BasicLandType
            | DecisionKind::CreatureType
            | DecisionKind::LandType
            | DecisionKind::CardType
            | DecisionKind::CounterKind
            | DecisionKind::Branch
            | DecisionKind::Player
            | DecisionKind::PlayerAtRandom
    )
}

/// Whether the resolution can pause at the operation. A draw can, because a
/// replacement can offer a choice (rule 616.1).
#[must_use]
pub fn waits(operation: &Operation) -> bool {
    blocks(operation).is_empty() && suspends(operation) || is_draw(operation)
}

/// Whether a rebuild can pause at an operation that waits.
fn staged(operation: &Operation) -> bool {
    if let Operation::Choose { kind, maximum, .. } = operation {
        return *maximum == 1 && scalar(*kind);
    }
    if matches!(
        operation,
        Operation::PayCost { .. } | Operation::ChooseOutsideCard { .. }
    ) {
        return true;
    }
    if let Operation::ApplyAction { kind, inputs, .. } = operation {
        // An order without a second place for the cards has only the
        // procedure of a program that does nothing else.
        return stages(*kind) && (*kind != ActionKind::ReorderRegionTop || inputs.len() > 3);
    }
    is_draw(operation)
}

/// Whether a procedure rebuilds the wait inside this action.
#[must_use]
pub fn stages(kind: ActionKind) -> bool {
    STAGED_ACTIONS.contains(&kind)
}

const fn is_draw(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            ..
        }
    )
}

/// Every instruction of the program that the resolution can pause at, in
/// order. The result is `None` if a group, a loop over objects or a loop in
/// a loop holds one.
#[must_use]
pub fn waiting_positions(program: &Program) -> Option<Vec<ChoicePosition>> {
    let mut found = Vec::new();
    collect(
        &program.operations,
        &waits,
        true,
        &mut Vec::new(),
        &mut found,
    )
    .then_some(found)
}

/// Whether a program offers its choices one after another among other effects
/// and conditions, and a rebuild can reach every one of them. The engine
/// resolves such a program instruction by instruction (rule 608.2c). A pause
/// is known by its number in `waiting_positions` and by the earlier answers.
#[must_use]
pub fn staged_sequence(program: &Program) -> bool {
    staged_gap(program).is_none()
}

/// The first condition that keeps the program from being a staged sequence.
/// The compiler names it in its refusal. One pass over the waiting positions.
#[must_use]
pub fn staged_gap(program: &Program) -> Option<StagedGap> {
    // New targets with draws and life changes behind them commit with the
    // answer, so no rebuild takes them.
    if beside_retarget(program) {
        return Some(StagedGap::Action(ActionKind::RetargetStackObject));
    }
    let Some(positions) = waiting_positions(program) else {
        return Some(StagedGap::Loop);
    };
    let mut choices = 0;
    for position in &positions {
        let Some(operation) = position
            .blocks(program)
            .and_then(|blocks| blocks.last()?.get(position.at))
        else {
            return Some(StagedGap::Position);
        };
        choices += usize::from(!is_draw(operation));
        // The encoding of cipher is the last instruction and rebuilds its
        // own wait (CR 702.99a). It asks for stages only after a choice.
        if !staged(operation) && (choices <= 1 || !encodes(operation)) {
            return Some(match operation {
                Operation::ApplyAction { kind, .. } => StagedGap::Action(*kind),
                Operation::Choose { .. } => StagedGap::ChoiceShape,
                Operation::PayCost { .. }
                | Operation::ChooseOutsideCard { .. }
                | Operation::ConstInt { .. }
                | Operation::ConstBool { .. }
                | Operation::ConstDuration { .. }
                | Operation::ConstScheduleBoundary { .. }
                | Operation::ConstEntryValueDomain { .. }
                | Operation::ConstVoteDomain { .. }
                | Operation::ConstCapturedRule { .. }
                | Operation::ConstCombatMembership { .. }
                | Operation::AsObjectSet { .. }
                | Operation::ConstSubtype { .. }
                | Operation::LoadCapture { .. }
                | Operation::Query { .. }
                | Operation::ResolveRegion { .. }
                | Operation::Select { .. }
                | Operation::SelectMatching { .. }
                | Operation::SelectEntering { .. }
                | Operation::CountMoves { .. }
                | Operation::AggregateObjects { .. }
                | Operation::ValidateTarget { .. }
                | Operation::CalculateCost { .. }
                | Operation::Capture { .. }
                | Operation::CheckedSubtractFloorZero { .. }
                | Operation::CheckedAdd { .. }
                | Operation::CheckedSubtract { .. }
                | Operation::CompareInt { .. }
                | Operation::CheckedDivide { .. }
                | Operation::CheckedNegate { .. }
                | Operation::IntegerFunction { .. }
                | Operation::CheckedMultiply { .. }
                | Operation::AsTarget { .. }
                | Operation::ProposeEvent { .. }
                | Operation::ProposeEventWithResult { .. }
                | Operation::ProposeZoneMoveThen { .. }
                | Operation::ReplaceDamage { .. }
                | Operation::NativeCall { .. }
                | Operation::EmitContribution { .. }
                | Operation::EmitSpellCostAdjustment { .. }
                | Operation::ChangeSpell { .. }
                | Operation::EmitPlayPermission { .. }
                | Operation::EmitProhibition { .. }
                | Operation::EmitProtection { .. }
                | Operation::EmitGraveyardExile { .. }
                | Operation::EmitDamageRule { .. }
                | Operation::EmitRestriction { .. }
                | Operation::If { .. }
                | Operation::ForEach { .. }
                | Operation::Simultaneous { .. }
                | Operation::Return
                | Operation::Fail { .. } => StagedGap::Position,
            });
        }
        if let Err(gap) = rebuild(program, position, Pause::Choice) {
            return Some(gap);
        }
    }
    // A card from outside the game is brought by the resolution itself, so
    // its choice is a step even when it is the one effect (rule 400.11b).
    let outside = program
        .operations
        .iter()
        .any(|operation| matches!(operation, Operation::ChooseOutsideCard { .. }));
    // A loop with one effect for each player is still one effect.
    let sequence = choices > 0
        && (outside
            || program
                .captures
                .iter()
                .any(|capture| capture.tag == crate::PROLIFERATE_TOTAL_CAPTURE)
            || effects(program) > 1
            || each::visit_effects(&program.operations) > 1
            || positions.iter().any(ChoicePosition::conditional)
            // Each visit of a loop that copies waits after the copies of the
            // earlier visits, and the copy alone has no loop of its own.
            || positions.iter().any(|position| {
                position.in_loop()
                    && position
                        .blocks(program)
                        .and_then(|blocks| blocks.last()?.get(position.at))
                        .is_some_and(|operation| {
                            matches!(
                                operation,
                                Operation::ApplyAction {
                                    kind: ActionKind::CopyStackObject,
                                    ..
                                }
                            )
                        })
            }));
    // A replaced draw in a visit waits after a batch of several players. That
    // batch is committed, so the record of the pause says which visit waits.
    let drawing_visits = choices == 0
        && positions.iter().any(ChoicePosition::in_loop)
        && batch_among_effects(program);
    (!sequence && !drawing_visits).then_some(StagedGap::OneEffect)
}

/// The instructions that change the game or wait. To look at the top cards is
/// a part of the choice that follows, so a look does not count.
fn effects(program: &Program) -> usize {
    program
        .operations
        .iter()
        .filter(|operation| {
            !read_only(operation)
                && !matches!(
                    operation,
                    Operation::Return
                        | Operation::ApplyAction {
                            kind: ActionKind::InspectLibraryTop,
                            ..
                        }
                )
        })
        .count()
}

/// Whether the program has one effect besides looking at cards. The procedure
/// of that action resolves it, so it needs no cursor (rule 701.25a).
#[must_use]
pub fn one_effect(program: &Program) -> bool {
    effects(program) <= 1
}

/// A condition of `staged_sequence` that a program does not meet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StagedGap {
    /// A group, a loop over objects or a loop in a loop holds a wait.
    Loop,
    /// The action that waits has no rebuild.
    Action(ActionKind),
    /// A choice of several values, or of a value that names an object.
    ChoiceShape,
    /// A position that no rebuild can name.
    Position,
    /// The program can end before the wait.
    Stop,
    /// A completed block captured a value that a later effect takes.
    CompletedCapture,
    /// A later instruction reads a record of a discard that the pause cannot
    /// keep.
    DiscardRecord,
    /// A parameter is written, or is a set of targets.
    Parameter,
    /// The program validates a target only after the wait.
    LaterTarget,
    /// A value has more than one definition.
    Definition,
    /// An earlier choice writes into a value.
    ChoiceOperand,
    /// A block that the rebuild does not enter defines a value.
    BlockValue,
    /// A player from before a change of control.
    ChangedController,
    /// A value of a type that the record does not hold.
    ValueType,
    /// A number that a filter took from a hidden zone.
    HiddenValue,
    /// The program has no choice, or one effect and no branch.
    OneEffect,
}

/// Whether a test of one object follows an operation that changes the state,
/// in the same block or in a block around it (rule 608.2c). Only the
/// instruction evaluator gives such a test the state at its own instruction,
/// so the engine runs the program through it. A test is a selection of at
/// most one object. The work is linear in the program.
#[must_use]
pub fn tests_after_effect(program: &Program) -> bool {
    test_follows(&program.operations, false)
}

/// Whether the program tests one object at all. A state change that the
/// program does not hold, such as a cost, makes each early test stale.
#[must_use]
pub fn tests_object(program: &Program) -> bool {
    test_follows(&program.operations, true)
}

fn test_follows(operations: &[Operation], mut changed: bool) -> bool {
    for operation in operations {
        if changed && matches!(operation, Operation::SelectMatching { maximum: 1, .. })
            || blocks(operation)
                .into_iter()
                .any(|block| test_follows(block, changed))
        {
            return true;
        }
        changed = changed || changes_state(operation);
    }
    false
}

/// Whether the program reads the new object of an exile that its linked
/// procedure makes. The object is there only after that action commits, so
/// the engine runs the program through its instruction evaluator. The work is
/// linear in the program.
#[must_use]
pub fn reads_after_linked_exile(program: &Program) -> bool {
    program
        .operations
        .iter()
        .skip_while(|operation| {
            !matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ManageLinkedExile,
                    ..
                }
            )
        })
        .any(|operation| {
            matches!(
                operation,
                Operation::Query {
                    kind: QueryKind::ImmediateSuccessorInRegion,
                    ..
                }
            )
        })
}

/// Whether a random discard follows a draw or a move of the same block, or a
/// branch puts another effect before it. Resolution applies the random discards of a complete effect list first, so
/// only the instruction evaluator keeps the printed order (rule 608.2c). The
/// work is linear in the program.
#[must_use]
pub fn random_discard_follows_change(program: &Program) -> bool {
    program
        .operations
        .iter()
        .skip_while(|operation| {
            !matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw | ProposalKind::ZoneMove,
                    ..
                }
            )
        })
        .any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::DiscardRandom,
                    ..
                }
            )
        })
        || branch_discard_follows_effect(&program.operations, false, &mut Effects::default())
}

/// The effects that the walk has passed.
#[derive(Default)]
struct Effects {
    outer: bool,
    branch: bool,
}

/// Whether a random discard follows another effect, where a branch holds the
/// discard or the effect. The walk reads each operation once.
fn branch_discard_follows_effect(
    operations: &[Operation],
    in_branch: bool,
    passed: &mut Effects,
) -> bool {
    operations.iter().any(|operation| {
        if let Operation::ApplyAction {
            kind: ActionKind::DiscardRandom,
            ..
        } = operation
        {
            return passed.branch || in_branch && passed.outer;
        }
        if matches!(
            operation,
            Operation::ProposeEvent { .. }
                | Operation::ProposeEventWithResult { .. }
                | Operation::ProposeZoneMoveThen { .. }
                | Operation::ApplyAction { .. }
                | Operation::NativeCall { .. }
        ) {
            if in_branch {
                passed.branch = true;
            } else {
                passed.outer = true;
            }
        }
        blocks(operation)
            .into_iter()
            .any(|block| branch_discard_follows_effect(block, true, passed))
    })
}

/// Whether a fact of a player or of the game is read after an operation that
/// can change it, in the same block or in a block around it (rule 608.2c).
/// The work is linear in the program.
#[must_use]
pub fn reads_fact_after_change(program: &Program) -> bool {
    fact_follows(&program.operations, false)
}

fn fact_follows(operations: &[Operation], mut changed: bool) -> bool {
    for operation in operations {
        let reads = matches!(
            operation,
            Operation::Query {
                kind: QueryKind::PlayerFact | QueryKind::PlayerSpeed | QueryKind::PlayerExtreme,
                ..
            }
        );
        if changed && reads
            || blocks(operation)
                .into_iter()
                .any(|block| fact_follows(block, changed))
        {
            return true;
        }
        changed = changed || changes_reads(operation);
    }
    false
}

/// Whether a size of a zone or a count of permanents is read after an
/// operation that can change it, in the same block or in a block around it
/// (rule 608.2c): "Draw a card. ... equal to the number of cards in your
/// hand". The work is linear in the program.
#[must_use]
pub fn reads_count_after_change(program: &Program) -> bool {
    count_follows(&program.operations, false)
}

fn count_follows(operations: &[Operation], mut changed: bool) -> bool {
    for operation in operations {
        if changed && matches!(operation, Operation::Query { kind, .. } if counts(*kind))
            || blocks(operation)
                .into_iter()
                .any(|block| count_follows(block, changed))
        {
            return true;
        }
        changed = changed || changes_reads(operation);
    }
    false
}

/// The queries that answer with the size of a set of cards or permanents.
const fn counts(kind: QueryKind) -> bool {
    matches!(
        kind,
        QueryKind::PlayerHandSize
            | QueryKind::PlayerGraveyardCardTypeCount
            | QueryKind::PlayerPartySize
            | QueryKind::RegionObjectCount
            | QueryKind::ControlledPermanentCount
            | QueryKind::ControlledPermanentColorCount
            | QueryKind::ControlledBasicLandCount
            | QueryKind::ControlledBasicLandTypeCount
            | QueryKind::ControlledSnowLandCount
            | QueryKind::ControlledCreaturesWithCounterCount
            | QueryKind::ControlledCreaturesPowerAtLeastCount
            | QueryKind::ControlledCreatureDistinctPowerCount
            | QueryKind::ControllerDevotion
    )
}

/// Whether the batch of the parts of several players (moves, life changes or
/// token creations) stands among other effects. Only the instruction evaluator
/// commits the batch before a later instruction reads the game (rules 608.2c
/// and 603.10a), so the engine runs such a program through it. The work is
/// linear in the program.
#[must_use]
pub fn batch_among_effects(program: &Program) -> bool {
    let (batches, others) = count_effects(&program.operations);
    batches > 0 && batches + others > 1
}

/// Whether a branch moves objects with a result. The move commits before the
/// next instruction reads that result (rule 608.2c). The work is linear in the
/// program.
#[must_use]
pub fn result_move_in_branch(program: &Program) -> bool {
    program.operations.iter().any(branch_moves_with_result)
}

fn branch_moves_with_result(operation: &Operation) -> bool {
    let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    else {
        return false;
    };
    then_operations.iter().chain(else_operations).any(|inner| {
        matches!(
            inner,
            Operation::ProposeEventWithResult {
                kind: ProposalKind::ZoneMove,
                ..
            }
        ) || branch_moves_with_result(inner)
    })
}

/// The batches of the parts of several players, and the other effects.
fn count_effects(operations: &[Operation]) -> (usize, usize) {
    let mut counted = (0, 0);
    for operation in operations {
        let inner = if let Operation::Simultaneous { operations, .. } = operation
            && operations
                .iter()
                .any(|operation| moves_for_each(operation) || changes_for_each(operation))
        {
            (1, 0)
        } else if read_only(operation) || matches!(operation, Operation::Return) {
            (0, 0)
        } else if blocks(operation).is_empty() {
            (0, 1)
        } else {
            blocks(operation)
                .into_iter()
                .map(count_effects)
                .fold((0, 0), |sum, next| (sum.0 + next.0, sum.1 + next.1))
        };
        counted = (counted.0 + inner.0, counted.1 + inner.1);
    }
    counted
}

fn moves_for_each(operation: &Operation) -> bool {
    matches!(operation, Operation::ForEach { item, operations, .. }
        if item.value_type == ValueType::Player && operations.iter().any(moves))
}

fn changes_for_each(operation: &Operation) -> bool {
    matches!(operation, Operation::ForEach { item, operations, .. }
        if item.value_type == ValueType::Player && operations.iter().any(changes_player))
}

/// A life change or a creation of one player's part.
fn changes_player(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange | ProposalKind::CreateToken,
            ..
        }
    ) || blocks(operation)
        .into_iter()
        .any(|block| block.iter().any(changes_player))
}

fn moves(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            ..
        }
    ) || blocks(operation)
        .into_iter()
        .any(|block| block.iter().any(moves))
}

/// Whether an operation reads the power, toughness or counters of one object
/// after an operation that can change them, in the same block or in a block
/// around it (rule 608.2c). The work is linear in the program.
#[must_use]
pub fn reads_number_after_change(program: &Program) -> bool {
    number_follows(&program.operations, false)
}

fn number_follows(operations: &[Operation], mut changed: bool) -> bool {
    for operation in operations {
        if changed && reads_object_number(operation)
            || blocks(operation)
                .into_iter()
                .any(|block| number_follows(block, changed))
        {
            return true;
        }
        changed = changed || within(operation, &changes_object_number);
    }
    false
}

/// Whether the program reads what a countered card became after it countered
/// the spell into another zone (rule 701.6a). The evaluator commits the
/// counter before that read. The work is linear in the program.
#[must_use]
pub fn reads_successor_after_counter(program: &Program) -> bool {
    program
        .operations
        .iter()
        .skip_while(|operation| {
            !matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CounterStackObjectTo,
                    ..
                }
            )
        })
        .any(|operation| {
            matches!(
                operation,
                Operation::Query {
                    kind: QueryKind::ImmediateSuccessorInRegion,
                    ..
                }
            )
        })
}

/// Whether the program selects a set of objects after it created a continuous
/// effect: the effect can change which objects the set holds (rules 608.2c
/// and 611.2c). The work is linear in the program.
#[must_use]
pub fn selects_after_continuous_effect(program: &Program) -> bool {
    set_follows(&program.operations, false)
}

fn set_follows(operations: &[Operation], mut changed: bool) -> bool {
    for operation in operations {
        if changed && selects_objects(operation)
            || blocks(operation)
                .into_iter()
                .any(|block| set_follows(block, changed))
        {
            return true;
        }
        changed = changed || within(operation, &creates_continuous_effect);
    }
    false
}

/// Whether a set of objects is read after an operation that can change it,
/// other than a plain move, draw, counter change, life change or damage of the
/// program itself before the read (rule 608.2c). The resolution already runs
/// through the instruction evaluator for those. The evaluator commits each
/// instruction before the next one reads the game. The work is linear in the
/// program.
#[must_use]
pub fn reads_set_after_other_change(program: &Program) -> bool {
    other_change_then_set(&program.operations, false, false)
}

fn other_change_then_set(operations: &[Operation], mut changed: bool, in_block: bool) -> bool {
    for operation in operations {
        let reads =
            selects_objects(operation) || matches!(operation, Operation::AggregateObjects { .. });
        if changed && reads
            || blocks(operation)
                .into_iter()
                .any(|block| other_change_then_set(block, changed, true))
        {
            return true;
        }
        let routed = !in_block
            && matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove
                        | ProposalKind::CounterChange
                        | ProposalKind::LifeChange
                        | ProposalKind::Damage
                        | ProposalKind::Draw,
                    ..
                } | Operation::ProposeEventWithResult { .. }
            );
        changed = changed || !routed && changes_reads(operation);
    }
    false
}

/// A target was chosen as the spell or ability was put on the stack, so its
/// selection is not a later reading of the board.
const fn selects_objects(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::Select { .. }
            | Operation::SelectMatching { .. }
            | Operation::SelectEntering { .. }
    ) && !matches!(
        operation,
        Operation::Select {
            selector: SelectorKind::LegalTargets | SelectorKind::LegalTargetsInGroup,
            ..
        }
    )
}

const fn creates_continuous_effect(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect | ActionKind::EntryContinuousEffect,
            ..
        }
    )
}

const fn reads_object_number(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::Query {
            kind: QueryKind::ObjectPower
                | QueryKind::ObjectToughness
                | QueryKind::TargetPower
                | QueryKind::TargetToughness
                | QueryKind::ObjectCounterCount
                | QueryKind::DamageUntilLethal
                | QueryKind::DamageUntilLethalFromResolving
                | QueryKind::ObjectReferenceCounterCount
                | QueryKind::ResolvingSourceCounterCount,
            ..
        } | Operation::AggregateObjects {
            measure: ObjectMeasure::Counters(_),
            ..
        }
    )
}

/// Actions whose programs the instruction cursor does not evaluate.
pub const ACTIONS_WITHOUT_CURSOR: [ActionKind; 7] = [
    ActionKind::MayDrawCards,
    ActionKind::MayBecomeCopyOfTarget,
    ActionKind::MayMoveObject,
    ActionKind::MayAttachObject,
    ActionKind::GraveyardAttachmentChoice,
    ActionKind::ChooseAndDestroyOneObject,
    ActionKind::PartitionDefendersAndRestrictBlocks,
];

/// Whether the operation or one of its blocks keeps the program from the
/// instruction cursor.
#[must_use]
pub fn bypasses_cursor(operation: &Operation) -> bool {
    within(operation, &|operation| {
        matches!(operation, Operation::ApplyAction { kind, .. }
            if ACTIONS_WITHOUT_CURSOR.contains(kind)
                || *kind == ActionKind::RevealHandDiscardByChooser)
    })
}

const fn changes_object_number(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            ..
        } | Operation::ProposeEventWithResult {
            kind: ProposalKind::CounterChange,
            ..
        } | Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect
                | ActionKind::EntryContinuousEffect
                | ActionKind::TransferCounters
                | ActionKind::DistributeCopiedCounterKinds
                | ActionKind::DistributeCounters
                | ActionKind::TransferChosenCounters
                | ActionKind::RemoveChosenCounters
                | ActionKind::MoveChosenCounters
                | ActionKind::RemoveChosenCountersOfKind
                | ActionKind::DistributeMovedCounters
                | ActionKind::MoveChosenCountersOfKind
                | ActionKind::DuplicateDepartedCounters
                | ActionKind::GiveAnotherOfEachCounter
                | ActionKind::RemoveAllCountersFromObject
                // An Equipment or Aura changes what it is attached to.
                | ActionKind::AttachSourceToTarget
                | ActionKind::AttachTargetToTarget
                | ActionKind::AttachObjects
                | ActionKind::UnattachObjects,
            ..
        }
    )
}

/// Whether the operation can wait for a decision.
#[must_use]
pub fn suspends(operation: &Operation) -> bool {
    !completes(operation)
}

/// Whether an earlier wait can write into this operand. A payment and a choice
/// of one value write only their result register, a choice of objects writes
/// only its captures, and a choice of counter numbers writes no register.
fn answers(operation: &Operation, register: Register) -> bool {
    !matches!(
        operation,
        Operation::PayCost { .. }
            | Operation::Choose { .. }
            | Operation::ChooseOutsideCard { .. }
            | Operation::ForEach { .. }
            | Operation::ApplyAction {
                kind: ActionKind::ObjectSelection
                    | ActionKind::PlayersObjectSelection
                    | ActionKind::BindLibrarySelection
                    | ActionKind::RemoveChosenCounters
                    | ActionKind::MoveChosenCounters
                    | ActionKind::RemoveChosenCountersOfKind
                    | ActionKind::DistributeMovedCounters
                    | ActionKind::MoveChosenCountersOfKind,
                ..
            }
    ) && suspends(operation)
        && reads(operation).contains(&register)
        || blocks(operation)
            .into_iter()
            .any(|block| block.iter().any(|inner| answers(inner, register)))
}

/// Whether the resolution always continues after the operation.
fn finishes(operation: &Operation) -> bool {
    !matches!(operation, Operation::Return | Operation::Fail { .. })
        && blocks(operation)
            .into_iter()
            .all(|block| block.iter().all(finishes))
}

fn captures(operation: &Operation) -> bool {
    matches!(operation, Operation::Capture { capture_tag, .. } if !gathered_capture(*capture_tag))
        || blocks(operation)
            .into_iter()
            .any(|block| block.iter().any(captures))
}

/// Whether the operation reads the result that an instruction captured, and
/// the waiting instruction does not replace.
fn loads_result(operation: &Operation, overwritten: &[CaptureSpec]) -> bool {
    matches!(operation, Operation::LoadCapture { capture_tag, .. }
        if *capture_tag >= FIRST_RESULT_CAPTURE
            && !gathered_capture(*capture_tag)
            && *capture_tag != DIE_RESULT_CAPTURE
            && overwritten.iter().all(|capture| capture.tag != *capture_tag))
        || blocks(operation)
            .into_iter()
            .any(|block| block.iter().any(|inner| loads_result(inner, overwritten)))
}

/// The captures that the answer of a waiting action writes.
fn written_captures(operation: &Operation) -> &'static [CaptureSpec] {
    if let Operation::ApplyAction { kind, .. } = operation
        && let ActionSuspension::TypedContinuationWithCaptures(captures) =
            kind.contract().suspension
    {
        captures
    } else {
        &[]
    }
}

/// Whether the operation, or one in its blocks, is wanted.
fn within(operation: &Operation, wanted: &impl Fn(&Operation) -> bool) -> bool {
    wanted(operation) || holds(operation, wanted)
}

/// Whether the operation reads what the resolution discarded.
const fn reads_discards(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::LoadCapture {
            capture_tag: DISCARDED_CARDS_CAPTURE | DISCARDED_COUNT_CAPTURE,
            ..
        }
    )
}

/// The registers that hold the discard mode of a set move.
fn discard_modes(operation: &Operation, modes: &mut BTreeSet<u16>) {
    if let Operation::ConstInt { out, value } = operation
        && *value == i64::from(ObjectSetZoneChangeMode::Discard.tag())
    {
        modes.insert(out.index);
    }
    for block in blocks(operation) {
        for operation in block {
            discard_modes(operation, modes);
        }
    }
}

/// Whether the operation makes a player discard chosen cards.
const fn discards(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::DiscardChosen
                | ActionKind::DrawThenDiscardChosen
                | ActionKind::DiscardHand
                | ActionKind::DiscardHands
                | ActionKind::DiscardRandom
                | ActionKind::TargetHandDiscardByChooser
                | ActionKind::RevealHandSpellDiscardByChooser,
            ..
        }
    )
}

/// Whether the operation can take the values that the program captured. A
/// choice of objects only gives an answer, and an action that changes the
/// order of a library creates no effect, so they take none.
fn takes_captures(operation: &Operation) -> bool {
    let creates_nothing = matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::ObjectSelection
                | ActionKind::PlayersObjectSelection
                | ActionKind::BindLibrarySelection
                | ActionKind::ReorderLibraryObjects
                | ActionKind::ShuffleLibrary,
            ..
        }
    );
    !creates_nothing
        && matches!(
            operation,
            Operation::ApplyAction { .. } | Operation::NativeCall { .. }
        )
        || blocks(operation)
            .into_iter()
            .any(|block| block.iter().any(takes_captures))
}

/// Whether the operation can change the state. A choice of a value or of
/// objects only gives an answer. The instructions after it use the answer.
fn changes_state(operation: &Operation) -> bool {
    if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        return then_operations
            .iter()
            .chain(else_operations)
            .any(changes_state);
    }
    let only_answers = matches!(
        operation,
        Operation::Choose { .. }
            | Operation::ApplyAction {
                kind: ActionKind::ObjectSelection | ActionKind::PlayersObjectSelection,
                ..
            }
    );
    !only_answers && !read_only(operation)
}

/// Whether a later read of the state can give another answer after the
/// operation. A reveal and a private look move no card and change no
/// characteristic; they only give knowledge (rules 701.20b and 401.5).
pub(crate) fn changes_reads(operation: &Operation) -> bool {
    // Asking each player and gathering the public answers changes no query.
    // In particular, both the turn order and the finite type domain can be
    // selected again when resuming in the middle of these visits.
    if each::public_visit(operation).is_some() {
        return false;
    }
    if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        return then_operations
            .iter()
            .chain(else_operations)
            .any(changes_reads);
    }
    let informs = matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::Reveal,
            ..
        } | Operation::ApplyAction {
            kind: ActionKind::InspectLibraryTop | ActionKind::InspectHand,
            ..
        }
    );
    !informs && changes_state(operation)
}

/// A filtered library walk must see the committed shuffle, including cards
/// moved into the library before it (rule 608.2c). Track the two branches
/// independently so a shuffle in one cannot affect a walk in the other.
/// Decisions with their own suspension protocol remain with their owners.
#[must_use]
pub fn walk_after_shuffle(program: &Program) -> bool {
    fn follows(block: &[Operation], shuffled: &mut bool) -> bool {
        for operation in block {
            if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                let mut alternative = *shuffled;
                if follows(then_operations, shuffled) || follows(else_operations, &mut alternative)
                {
                    return true;
                }
                *shuffled |= alternative;
            } else if matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ShuffleLibrary,
                    ..
                }
            ) {
                *shuffled = true;
            } else if *shuffled
                && matches!(
                    operation,
                    Operation::Select {
                        selector: SelectorKind::TopObjectsThroughMatch,
                        ..
                    }
                )
            {
                return true;
            }
        }
        false
    }

    program
        .required_capabilities
        .contains(&crate::Capability::CoreAction(ActionKind::ShuffleLibrary))
        && !program
            .required_capabilities
            .contains(&crate::Capability::PlayerDecision)
        && follows(&program.operations, &mut false)
        && program.operations.iter().all(completes)
        && !program.operations.iter().any(bypasses_cursor)
}

/// Whether the operation is a change of a library that
/// [`reads_library_after_change`] sees.
#[must_use]
pub fn changes_library(operation: &Operation) -> bool {
    if let Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } =
        operation
    {
        return operations.iter().any(changes_library);
    }
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::OfferPlays
                | ActionKind::ShuffleLibrary
                | ActionKind::PlaceTargetAtLibraryBottom,
            ..
        } | Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            ..
        } | Operation::ProposeEventWithResult {
            kind: ProposalKind::ZoneMove,
            ..
        }
    )
}

/// Whether an end of a library is selected after an offer of plays, a shuffle
/// or a move. Only the instruction evaluator reads the library as those left
/// it (rule 608.2c). A loop that moves a card is a change for the reads after
/// it. A read inside a loop is not seen. The work is linear in the program.
#[must_use]
pub fn reads_library_after_change(program: &Program) -> bool {
    fn follows(operations: &[Operation], changed: &mut bool) -> bool {
        for operation in operations {
            if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                let mut other = *changed;
                if follows(then_operations, changed) || follows(else_operations, &mut other) {
                    return true;
                }
                *changed |= other;
            } else if *changed
                && matches!(
                    operation,
                    Operation::Select {
                        selector: SelectorKind::TopObjectsInRegion
                            | SelectorKind::BottomObjectsInRegion,
                        ..
                    }
                )
            {
                return true;
            } else if changes_library(operation) {
                *changed = true;
            }
        }
        false
    }

    !program.operations.iter().any(bypasses_cursor) && follows(&program.operations, &mut false)
}

/// Whether a private look, or a reveal of the top cards of a library, follows
/// an operation that can change those zones: earlier in the same block, in a
/// block around it, or anywhere in a repetition that holds it. Only the
/// instruction evaluator reads the zone as the earlier instructions left it
/// (rule 608.2c). A program with an action that the cursor does not evaluate
/// keeps its own procedure, which reads the zone after that action. The work
/// is linear in the program.
#[must_use]
pub fn looks_after_change(program: &Program) -> bool {
    !program.operations.iter().any(bypasses_cursor) && look_follows(&program.operations, false)
}

fn look_follows(operations: &[Operation], mut changed: bool) -> bool {
    let mut tops = Vec::new();
    for operation in operations {
        let looks = if let Operation::ApplyAction {
            kind: ActionKind::InspectLibraryTop | ActionKind::InspectHand,
            ..
        } = operation
        {
            true
        } else if let Operation::ProposeEvent {
            kind: ProposalKind::Reveal,
            inputs,
        } = operation
        {
            inputs.first().is_some_and(|cards| tops.contains(cards))
        } else {
            false
        };
        if changed && looks {
            return true;
        }
        if let Operation::Select {
            out,
            selector: SelectorKind::TopObjectsInRegion | SelectorKind::TopLibraryCardsOfPlayers,
            ..
        } = operation
        {
            tops.push(*out);
        }
        let inner = blocks(operation);
        let repeated = matches!(operation, Operation::ForEach { .. })
            && inner.iter().any(|block| block.iter().any(changes_reads));
        if inner
            .into_iter()
            .any(|block| look_follows(block, changed || repeated))
        {
            return true;
        }
        changed = changed || changes_reads(operation);
    }
    false
}

/// A read whose answer an earlier effect of the same program could change.
const fn reads_state(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::Query { .. }
            | Operation::Select { .. }
            | Operation::SelectMatching { .. }
            | Operation::SelectEntering { .. }
            | Operation::CountMoves { .. }
            | Operation::AggregateObjects { .. }
    )
}

/// Whether the operation finishes without waiting for a decision.
#[must_use]
pub fn completes(operation: &Operation) -> bool {
    match operation {
        Operation::Choose { .. }
        | Operation::PayCost { .. }
        | Operation::ChooseOutsideCard { .. } => false,
        Operation::ApplyAction { kind, inputs, .. } => matches!(
            kind.invocation_suspension(inputs.len()),
            ActionSuspension::Never
        ),
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => then_operations.iter().chain(else_operations).all(completes),
        Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } => operations.iter().all(completes),
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }
        | Operation::ConstSubtype { .. }
        | Operation::LoadCapture { .. }
        | Operation::Query { .. }
        | Operation::ResolveRegion { .. }
        | Operation::Select { .. }
        | Operation::SelectMatching { .. }
        | Operation::SelectEntering { .. }
        | Operation::CountMoves { .. }
        | Operation::AggregateObjects { .. }
        | Operation::ValidateTarget { .. }
        | Operation::CalculateCost { .. }
        | Operation::Capture { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::IntegerFunction { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::AsTarget { .. }
        | Operation::ProposeEvent { .. }
        | Operation::ProposeEventWithResult { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::NativeCall { .. }
        | Operation::EmitContribution { .. }
        | Operation::EmitSpellCostAdjustment { .. }
        | Operation::ChangeSpell { .. }
        | Operation::EmitPlayPermission { .. }
        | Operation::EmitProhibition { .. }
        | Operation::EmitProtection { .. }
        | Operation::EmitGraveyardExile { .. }
        | Operation::EmitDamageRule { .. }
        | Operation::EmitRestriction { .. }
        | Operation::Return
        | Operation::Fail { .. } => true,
    }
}

#[cfg(test)]
#[path = "choice_prefix_tests.rs"]
mod tests;

#[cfg(test)]
mod named_counter_move_tests {
    use super::*;

    #[test]
    fn named_kind_choice_stages_and_does_not_write_its_operands() {
        let inputs = vec![
            Register::new(0, ValueType::Player),
            Register::new(1, ValueType::ObjectSet),
            Register::new(2, ValueType::Target),
            Register::new(3, ValueType::Int),
            Register::new(4, ValueType::Int),
            Register::new(5, ValueType::Int),
        ];
        let action = Operation::ApplyAction {
            kind: ActionKind::MoveChosenCountersOfKind,
            inputs: inputs.clone(),
            continuation_slot: None,
            item_bound: 1,
        };
        assert!(STAGED_ACTIONS.contains(&ActionKind::MoveChosenCountersOfKind));
        assert!(suspends(&action));
        assert!(changes_object_number(&action));
        for input in inputs {
            assert!(!answers(&action, input));
        }
    }
}
