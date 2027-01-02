//! Invocation requirements for verified programs routed through the evaluator.

use vizier_rules::{
    ActionInvocation, ActionKind, Operation, Program, ProgramAction, ProgramInvocations,
    ProposalKind, RandomHandProcedureKind, Register, ResourceSequenceMode, SelectorKind, ValueType,
    inspect_invocations,
};

pub(super) const fn uses_evaluator(kind: ActionKind) -> bool {
    matches!(
        kind,
        ActionKind::SampleUncalledCoinsPerObject
            | ActionKind::ObjectSelection
            | ActionKind::ShuffleGraveyard
            | ActionKind::BindLibrarySelection
            | ActionKind::ConductBidding
            | ActionKind::ConductVote
            | ActionKind::Awaken
            | ActionKind::CipherEncode
            | ActionKind::Clash
            | ActionKind::PublicLibraryPileChoice
            | ActionKind::AdjustExistingCounters
            | ActionKind::RemoveChosenCounters
            | ActionKind::MoveChosenCounters
            | ActionKind::RemoveChosenCountersOfKind
            | ActionKind::MoveChosenCountersOfKind
            | ActionKind::DistributeMovedCounters
            | ActionKind::BoundedPlayerDraws
            | ActionKind::SimultaneousSacrifice
            | ActionKind::PlayersObjectSelection
            | ActionKind::RingTemptation
            | ActionKind::AttackingTokenBatchWithDelayedSacrifice
            | ActionKind::CreateCopiesForEachOpponent
            | ActionKind::CreationBatchWithDelayedEffect
            | ActionKind::OfferAttackingCopiesForOtherOpponents
            | ActionKind::DistributeCopiedCounterKinds
            | ActionKind::DistributeCountersAtResolution
            | ActionKind::Discover
            | ActionKind::DiscoverWithResult
            | ActionKind::EnergyCast
            | ActionKind::WaterbendOrDiscard
            | ActionKind::PerformBlight
            | ActionKind::RollDie
            | ActionKind::RollKeepHighest
            | ActionKind::RollDice
            | ActionKind::FlipCoins
            | ActionKind::FlipCalledCoins
            | ActionKind::FlipUntilLoss
            | ActionKind::PutTappedAttacking
            | ActionKind::PutAttackingWithChoice
            | ActionKind::PutAttackingPlayer
            | ActionKind::SearchBasicLandToBattlefield
            | ActionKind::RegionCardSelection
            | ActionKind::RememberPlayer
            | ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient
            | ActionKind::Populate
            | ActionKind::Proliferate
            | ActionKind::CardCopyCast
            | ActionKind::RevealedDraw
            | ActionKind::OfferPlays
            | ActionKind::PayResourceOrLoseLife
            | ActionKind::VentureIntoDungeon
            | ActionKind::VentureIntoUndercity
            | ActionKind::RevealCreatureWithCountersAndHexproof
            | ActionKind::Explore
            | ActionKind::Connive
            | ActionKind::SubsetPhaseOut
            | ActionKind::PhaseOutControlledPermanents
            | ActionKind::PhaseOutObjects
            | ActionKind::PhaseInObjects
            | ActionKind::TurnExiledCardsFaceUp
            | ActionKind::GainSuspend
            | ActionKind::PlotExiledCards
            | ActionKind::ReturnTargetAndOwnedAurasToOwnersHands
            | ActionKind::AuraReturn
            | ActionKind::DrawRevealDiscardUnlessCardTypes
            | ActionKind::Recruit
            | ActionKind::DrawThenDiscardChosen
            | ActionKind::LibraryTopChoiceAfterDraw
            | ActionKind::DiscardChosen
            | ActionKind::RandomHandProcedure
            | ActionKind::CreateChosenSourceDamagePrevention
            | ActionKind::ShieldObjectFromChosenSource
            | ActionKind::SpecialDamagePrevention
            | ActionKind::CreateChosenSourceDamageRedirection
            | ActionKind::PreventChosenSourceDamageToTarget
            | ActionKind::CreateChosenSourceDamageReflection
            | ActionKind::ChooseDamageSource
            | ActionKind::CreateUnblockedCombatDamagePrevention
    )
}

/// Whether a triggered program makes a player that no target names choose the
/// cards that they discard (rule 701.9b). The instruction cursor owns that
/// decision, whether the number is printed or computed (rule 608.2h). The work
/// is linear in the program.
pub(super) fn untargeted_chosen_discard(program: &Program) -> bool {
    program.kind == vizier_rules::ProgramKind::TriggerResolution
        && vizier_content_magic::decode_group_discard(program).is_none()
        && !program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::ValidateTarget { .. }))
        && program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::TargetHandDiscardByChooser,
                    ..
                }
            )
        })
}

/// A draw can retain its instruction cursor when all surrounding actions have
/// a planner here. Procedures with their own decisions enter through their
/// existing owner, which resumes their draw tail after that decision.
pub(super) fn admits_draw(program: &Program) -> bool {
    program
        .required_capabilities
        .contains(&vizier_rules::Capability::DrawProposal)
        && knows_actions(program)
}

/// Whether the instruction cursor owns each action of `program` that can ask
/// a question. A program with another one keeps the owner of that action.
pub(super) fn knows_actions(program: &Program) -> bool {
    inspect_invocations(program).actions.iter().all(|action| {
        action
            .kind
            .invocation_suspension(action.integer_inputs.len())
            == vizier_rules::ActionSuspension::Never
            || uses_evaluator(action.kind)
    })
}

/// A program that reads a running total of what its instructions did.
pub(super) fn reads_performed_totals(program: &Program) -> bool {
    program
        .captures
        .iter()
        .any(|capture| vizier_rules::performed_total_capture(capture.tag))
}

/// A program that reads what an earlier instruction did.
/// Only the instruction cursor records those results, after the instruction
/// commits (rules 608.2c and 608.2h). Work is linear in the captures.
pub(super) fn reads_performed_counts(program: &Program) -> bool {
    program.captures.iter().any(|capture| {
        vizier_rules::performed_total_capture(capture.tag)
            || [
                vizier_rules::DISCARDED_COUNT_CAPTURE,
                vizier_rules::DISCARDED_CARDS_CAPTURE,
                vizier_rules::PERFORMED_SACRIFICES_CAPTURE,
                vizier_rules::SACRIFICED_OBJECTS_CAPTURE,
            ]
            .contains(&capture.tag)
    })
}

/// Whether an instruction puts an object onto the battlefield attacking what
/// its controller chooses. A token that attacks a stated player or one of that
/// player's planeswalkers asks too (rule 508.4). Work is linear in the program.
pub(super) fn asks_attacked(program: &Program) -> bool {
    fn holds(operation: &Operation, sides: &mut Vec<Register>) -> bool {
        if matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::PutAttackingWithChoice,
                ..
            }
        ) {
            return true;
        }
        if let Operation::ConstBool { out, value: true } = operation {
            sides.push(*out);
        }
        // A sixth input after a stated player says whether that player's
        // planeswalkers serve too.
        if let Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            inputs,
        } = operation
            && inputs.len() == 6
            && inputs[4].value_type == ValueType::Player
            && sides.contains(&inputs[5])
        {
            return true;
        }
        vizier_rules::register_flow::blocks(operation)
            .into_iter()
            .any(|block| block.iter().any(|operation| holds(operation, sides)))
    }
    let mut sides = Vec::new();
    program
        .operations
        .iter()
        .any(|operation| holds(operation, &mut sides))
}

pub(super) fn requires_evaluator(invocations: &ProgramInvocations) -> bool {
    invocations.chooses
        || invocations.actions.iter().any(|action| {
            if action.kind == ActionKind::RandomHandProcedure {
                // A routing capability also includes noninteractive modes. Unknown
                // operands require a choice-capable invocation; only a known typed
                // noninteractive mode may use the separate staging owner.
                action
                    .integer_inputs
                    .get(1)
                    .copied()
                    .flatten()
                    .and_then(RandomHandProcedureKind::from_operand)
                    .is_none_or(RandomHandProcedureKind::requires_player_choice)
            } else if action.kind == ActionKind::Cloak {
                action
                    .integer_inputs
                    .get(2)
                    .copied()
                    .flatten()
                    .and_then(vizier_rules::CloakProcedure::from_tag)
                    .is_none_or(|mode| mode == vizier_rules::CloakProcedure::DisguiseSubset)
            } else if action.kind == ActionKind::EachPlayerResourceSequence {
                resource_mode(action)
                    == Some(ResourceSequenceMode::CoordinatedTapAndLandDestruction)
            } else if action.kind == ActionKind::ExileTopForPlay {
                action
                    .kind
                    .invocation_suspension(action.integer_inputs.len())
                    == vizier_rules::ActionSuspension::TypedContinuation
            } else if action.kind == ActionKind::DiscardHand {
                // The first operand is always the player. Only the
                // restock bonus requires a discard receipt.
                action.integer_inputs.len() != 1
            } else if action.kind == ActionKind::MoveHandsToLibraries {
                hand_transfer_mode(action)
                    == Some(vizier_rules::HandLibraryTransfer::HandWithRestock)
            } else {
                uses_evaluator(action.kind)
            }
        })
}

pub(super) fn hand_transfer_mode(
    action: &ActionInvocation,
) -> Option<vizier_rules::HandLibraryTransfer> {
    let mode = action.integer_inputs.get(1).copied().flatten()?;
    vizier_rules::HandLibraryTransfer::from_operand(mode)
}

pub(super) fn resource_mode(action: &ActionInvocation) -> Option<ResourceSequenceMode> {
    let mode = action.integer_inputs.get(1).copied().flatten()?;
    ResourceSequenceMode::from_tag(u8::try_from(mode).ok()?)
}

pub(super) fn has_coordinated_sequence(program: &Program) -> bool {
    program
        .required_capabilities
        .contains(&vizier_rules::Capability::CoreAction(
            ActionKind::EachPlayerResourceSequence,
        ))
        && inspect_invocations(program).actions.iter().any(|action| {
            action.kind == ActionKind::EachPlayerResourceSequence
                && resource_mode(action)
                    == Some(ResourceSequenceMode::CoordinatedTapAndLandDestruction)
        })
}

/// How the other work of a program sits around one action that moves every
/// player's hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HandBatch {
    /// No such action, or the whole-effect path keeps the printed order.
    InOrder,
    /// Draws follow library shuffles. The whole-effect path keeps this order
    /// for a spell, but it commits the draws of an ability first.
    DrawsAfterShuffle,
    /// The whole-effect path commits effects by kind and answers every read
    /// before the first of them, so it cannot keep this order.
    NeedsCursor,
}

/// The order of the program is that of its instructions (rules 608.2c and
/// 608.2e). Work is linear in the program.
pub(super) fn hand_batch(program: &Program) -> HandBatch {
    let operations = &program.operations;
    let Some(batch) = operations.iter().position(holds_hand_batch) else {
        return if draws_after_placed_shuffle(operations) {
            HandBatch::DrawsAfterShuffle
        } else {
            HandBatch::InOrder
        };
    };
    if !is_hand_batch(&operations[batch])
        || !operations[..batch].iter().all(super::read_only_operation)
    {
        return HandBatch::NeedsCursor;
    }
    let (mut shuffled, mut drawn) = (false, false);
    for operation in &operations[batch + 1..] {
        match follower(operation) {
            Follower::Silent => {}
            Follower::Shuffle => shuffled = true,
            Follower::Draw => drawn = true,
            Follower::Other => return HandBatch::NeedsCursor,
        }
    }
    if shuffled && drawn {
        HandBatch::DrawsAfterShuffle
    } else {
        HandBatch::InOrder
    }
}

/// One card goes into a library, which is shuffled, and cards are then drawn
/// (rule 608.2c). Work is linear in the program.
fn draws_after_placed_shuffle(operations: &[Operation]) -> bool {
    let mut placed = false;
    let mut shuffled = false;
    for operation in operations {
        if let Operation::ApplyAction { kind, .. } = operation {
            placed |= *kind == ActionKind::PlaceTargetAtLibraryBottom;
            shuffled |= placed && *kind == ActionKind::ShuffleLibrary;
        }
        if shuffled && matches!(follower(operation), Follower::Draw) {
            return true;
        }
    }
    false
}

fn is_hand_batch(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::DiscardHands | ActionKind::MoveHandsToLibraries,
            ..
        }
    )
}

fn holds_hand_batch(operation: &Operation) -> bool {
    if let Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } =
        operation
    {
        operations.iter().any(holds_hand_batch)
    } else if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        then_operations
            .iter()
            .chain(else_operations)
            .any(holds_hand_batch)
    } else {
        is_hand_batch(operation)
    }
}

/// What an operation after a hand batch does on the whole-effect path.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Follower {
    /// It changes nothing and reads nothing that the batch changed.
    Silent,
    Shuffle,
    Draw,
    Other,
}

fn follower(operation: &Operation) -> Follower {
    if matches!(
        operation,
        Operation::ConstInt { .. }
            | Operation::Return
            | Operation::Select {
                selector: SelectorKind::PlayersInTurnOrder,
                ..
            }
    ) || matches!(operation, Operation::ApplyAction { kind, .. } if kind.is_resolving_spell_exit())
    {
        Follower::Silent
    } else if matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::ShuffleLibrary,
            ..
        }
    ) {
        Follower::Shuffle
    } else if matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            ..
        }
    ) {
        Follower::Draw
    } else if let Operation::ForEach { operations, .. } = operation {
        // A loop over the players does one of these for each of them.
        let mut effects = operations
            .iter()
            .map(follower)
            .filter(|effect| *effect != Follower::Silent);
        let first = effects.next().unwrap_or(Follower::Silent);
        if effects.all(|effect| effect == first) {
            first
        } else {
            Follower::Other
        }
    } else {
        Follower::Other
    }
}

/// Rules 104.2b and 608.2c. "If ..., you win the game" reads what the
/// instructions before it left, so those commit first. Work is linear in
/// the program.
pub(super) fn wins_after_effect(program: &Program) -> bool {
    use vizier_rules::Operation;

    fn walk(operations: &[Operation], effect: &mut bool) -> bool {
        operations.iter().any(|operation| {
            if let Operation::ApplyAction { kind, .. } = operation {
                if *kind == ActionKind::WinGame {
                    return *effect;
                }
                *effect = true;
                false
            } else if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                let (mut taken, mut other) = (*effect, *effect);
                let won = walk(then_operations, &mut taken) || walk(else_operations, &mut other);
                *effect = taken || other;
                won
            } else if let Operation::ForEach { operations, .. }
            | Operation::Simultaneous { operations, .. } = operation
            {
                walk(operations, effect)
            } else {
                *effect |=
                    !super::read_only_operation(operation) && *operation != Operation::Return;
                false
            }
        })
    }

    walk(&program.operations, &mut false)
}

/// Stage each player proposal before evaluating the following operands.
pub(super) fn has_ordered_player_proposals(program: &Program) -> bool {
    use vizier_rules::{Operation, ProposalKind};

    let mut proposals = 0;
    for operation in &program.operations {
        match operation {
            Operation::ProposeEvent {
                kind: ProposalKind::Draw | ProposalKind::LifeChange,
                ..
            } => proposals += 1,
            Operation::Return => {}
            operation if super::read_only_operation(operation) => {}
            _ => return false,
        }
    }
    proposals >= 2
}

/// Drawing and moving the top of a library both consume the same cards.
/// Advance the instruction cursor after each proposal so the next one
/// observes the actual library after replacements (rules 608.2c and 608.2h).
pub(super) fn draw_and_library_movement(program: &Program) -> bool {
    use vizier_rules::{Capability, Operation, SelectorKind};
    let capabilities = &program.required_capabilities;
    capabilities.contains(&Capability::DrawProposal)
        && capabilities.contains(&Capability::ZoneMoveProposal)
        && !capabilities
            .iter()
            .any(|capability| matches!(capability, Capability::CoreAction(_)))
        && program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::Select {
                    selector: SelectorKind::TopObjectsInRegion
                        | SelectorKind::BottomObjectsInRegion,
                    ..
                }
            )
        })
}

/// Rules 121.1 and 608.2c. A draw takes the top card. A later instruction
/// that reads the top of a library sees what the draw left, also in a branch.
pub(super) fn reads_library_top_after_draw(program: &Program) -> bool {
    use vizier_rules::{Capability, Operation, ProposalKind, SelectorKind};

    fn walk(operations: &[Operation], drawn: &mut bool) -> bool {
        operations.iter().any(|operation| match operation {
            Operation::Select {
                selector:
                    SelectorKind::TopObjectsInRegion
                    | SelectorKind::TopLibraryCardsOfPlayers
                    | SelectorKind::TopObjectsThroughMatch
                    | SelectorKind::TopObjectsThroughManaValue,
                ..
            } => *drawn,
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                ..
            } => {
                *drawn = true;
                false
            }
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                let mut taken = *drawn;
                let mut other = *drawn;
                let read = walk(then_operations, &mut taken) || walk(else_operations, &mut other);
                *drawn = taken || other;
                read
            }
            Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
                walk(operations, drawn)
            }
            _ => false,
        })
    }

    program
        .required_capabilities
        .contains(&Capability::DrawProposal)
        && walk(&program.operations, &mut false)
}

/// Rule 608.2h. A later graveyard selection must read the state after
/// earlier movement and replacements. The evaluator stages each batch
/// before evaluating the next instruction.
pub(super) fn reads_graveyard_after_move(program: &Program) -> bool {
    use vizier_rules::{Capability, Operation, ProposalKind, RegionKind, SelectorKind};

    let capabilities = &program.required_capabilities;
    if !capabilities.contains(&Capability::RegionQuery)
        || !capabilities.contains(&Capability::CandidateSelection)
        || capabilities.contains(&Capability::PlayerDecision)
    {
        return false;
    }
    let mut changed = false;
    for operation in &program.operations {
        if changed
            && matches!(
                operation,
                Operation::ResolveRegion {
                    kind: RegionKind::Graveyard,
                    ..
                } | Operation::Select {
                    selector: SelectorKind::ObjectsInGraveyardsOfPlayers,
                    ..
                }
            )
        {
            return true;
        }
        changed |= matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                ..
            } | Operation::ApplyAction {
                kind: ActionKind::DestroyObject
                    | ActionKind::DestroyObjects
                    | ActionKind::SacrificeObject
                    | ActionKind::DiscardHand,
                ..
            }
        ) || (matches!(operation, Operation::Simultaneous { .. })
            && capabilities.contains(&Capability::ZoneMoveProposal));
    }
    false
}

/// CR 608.2c, 608.2h. A source placement guarded by battlefield presence
/// must commit before a later instruction reads the source's counter total.
pub(super) fn counts_after_guarded_placement(program: &Program) -> bool {
    use vizier_rules::{Capability, Operation, ProposalKind, QueryKind};
    let capabilities = &program.required_capabilities;
    if !capabilities.contains(&Capability::CounterChangeProposal)
        || !capabilities.contains(&Capability::StateQuery)
    {
        return false;
    }
    let mut operations = program.operations.iter();
    operations.any(|op| {
        matches!(op,
        Operation::If { then_operations, else_operations, .. }
        if else_operations.is_empty() && matches!(then_operations.last(),
            Some(Operation::ProposeEvent { kind: ProposalKind::CounterChange, .. })))
    }) && operations.any(|op| {
        matches!(
            op,
            Operation::Query {
                kind: QueryKind::ObjectReferenceCounterCount,
                ..
            }
        )
    })
}

/// A counter proposal can change membership in the next instruction's set
/// (CR 608.2c). Replacements must finish before selecting that set.
pub(super) fn selects_after_counter_change(program: &Program) -> bool {
    use vizier_rules::{Capability, ObjectPredicate, Operation, ProposalKind};
    fn reads_counter(predicate: &ObjectPredicate) -> bool {
        matches!(
            predicate,
            ObjectPredicate::HasCounter
                | ObjectPredicate::Modified
                | ObjectPredicate::CounterCount { .. }
                | ObjectPredicate::State(vizier_rules::ObjectStateFact::Suspended)
        ) || predicate.children().iter().any(reads_counter)
    }
    // One instruction can place on each member of a set.
    fn places(operation: &Operation) -> bool {
        if let Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } =
            operation
        {
            return operations.iter().any(places);
        }
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                ..
            }
        )
    }
    let capabilities = &program.required_capabilities;
    if !capabilities.contains(&Capability::CounterChangeProposal)
        || !capabilities.contains(&Capability::CandidateSelection)
    {
        return false;
    }
    let mut operations = program.operations.iter();
    operations.any(places)
        && operations.any(|op| {
            matches!(op,
        Operation::SelectMatching { predicate, .. } if reads_counter(predicate))
        })
}

/// CR 608.2c, 608.2h. A later selection, even in a conditional instruction,
/// sees the tokens that actually entered after replacements. Let the cursor
/// commit the proposal before the selector runs.
pub(super) fn selects_after_token_creation(program: &Program) -> bool {
    use vizier_rules::{Capability, Operation, ProposalKind, SelectorKind};

    fn reads_region(operation: &Operation) -> bool {
        match operation {
            Operation::Select {
                selector: SelectorKind::ObjectsInRegion,
                ..
            } => true,
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => then_operations
                .iter()
                .chain(else_operations)
                .any(reads_region),
            _ => false,
        }
    }

    let capabilities = &program.required_capabilities;
    if !capabilities.contains(&Capability::CreateTokenProposal)
        || !capabilities.contains(&Capability::CandidateSelection)
    {
        return false;
    }
    let mut operations = program.operations.iter();
    operations.any(|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                ..
            }
        )
    }) && operations.any(reads_region)
}

/// CR 608.2c, 608.2h. A value over a set that is selected after an earlier
/// move, draw, counter change, life change or damage reads what that
/// instruction did. The cursor commits it before the selection. One pass over
/// the program.
pub(super) fn measures_after_effect(program: &Program) -> bool {
    use vizier_rules::{Operation, ProposalKind, Register};

    fn walk(operations: &[Operation], changed: &mut bool, late: &mut Vec<Register>) -> bool {
        operations.iter().any(|operation| match operation {
            Operation::ProposeEvent {
                kind:
                    ProposalKind::ZoneMove
                    | ProposalKind::CounterChange
                    | ProposalKind::LifeChange
                    | ProposalKind::Damage
                    | ProposalKind::Draw,
                ..
            } => {
                *changed = true;
                false
            }
            Operation::Select { out, .. } => {
                if *changed {
                    late.push(*out);
                }
                false
            }
            Operation::SelectMatching { out, objects, .. } => {
                if late.contains(objects) {
                    late.push(*out);
                }
                false
            }
            Operation::AggregateObjects { objects, .. } => late.contains(objects),
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                let mut taken = *changed;
                let mut other = *changed;
                let read = walk(then_operations, &mut taken, late)
                    || walk(else_operations, &mut other, late);
                *changed = taken || other;
                read
            }
            Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
                walk(operations, changed, late)
            }
            _ => false,
        })
    }

    walk(&program.operations, &mut false, &mut Vec::new())
}

/// CR 608.2c, 608.2i. A count of the turn's moves after an instruction that
/// can make one reads what that instruction did, so the cursor commits it
/// first. Every operation can make a move unless it is named here as one that
/// cannot: staging costs time, and an early read gives a wrong number. Each
/// block is read at most twice.
pub(super) fn counts_moves_after_effect(program: &Program) -> bool {
    use vizier_rules::Operation;

    fn walk<'a>(operations: &'a [Operation], before: &mut Vec<&'a Operation>) -> bool {
        operations.iter().any(|operation| match operation {
            Operation::CountMoves { moves, .. } => before
                .iter()
                .any(|earlier| can_record(earlier, moves.event)),
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                let start = before.len();
                let read = walk(then_operations, before);
                let taken = before.split_off(start);
                let read = read || walk(else_operations, before);
                before.extend(taken);
                read
            }
            // A later pass of a loop reads what an earlier pass did.
            Operation::ForEach { operations, .. } => {
                walk(operations, before) || walk(operations, before)
            }
            Operation::Simultaneous { operations, .. } => walk(operations, before),
            other => {
                before.push(other);
                false
            }
        })
    }

    walk(&program.operations, &mut Vec::new())
}

/// Whether `operation` can record an event that `counted` names.
fn can_record(operation: &vizier_rules::Operation, counted: vizier_rules::HistoryEvent) -> bool {
    use vizier_rules::{ActionKind, HistoryEvent, HistoryZone, Operation, ProposalKind};

    // No instruction declares an attacker (rule 508.4).
    if matches!(
        counted,
        HistoryEvent::Attack | HistoryEvent::AttackOnPlayer | HistoryEvent::CombatAttack
    ) {
        return false;
    }
    // A spell is cast, and only a cast puts one on the stack.
    let casts = matches!(
        counted,
        HistoryEvent::Move {
            to: Some(HistoryZone::Stack),
            ..
        }
    );
    // A draw and a discard cannot make these.
    let apart = casts
        || matches!(
            counted,
            HistoryEvent::Move {
                to: Some(HistoryZone::Battlefield),
                ..
            } | HistoryEvent::Creation
                | HistoryEvent::DamageTaken
                | HistoryEvent::DamageDealt { .. }
                | HistoryEvent::Sacrifice
        );
    match operation {
        Operation::ProposeEvent { kind, .. } | Operation::ProposeEventWithResult { kind, .. } => {
            match kind {
                ProposalKind::Damage => matches!(
                    counted,
                    HistoryEvent::DamageTaken | HistoryEvent::DamageDealt { .. }
                ),
                ProposalKind::LifeChange
                | ProposalKind::CounterChange
                | ProposalKind::TapState
                | ProposalKind::Reveal
                | ProposalKind::RecordChosenValue => false,
                ProposalKind::Draw | ProposalKind::Discard => !apart,
                ProposalKind::ZoneMove
                | ProposalKind::CreateToken
                | ProposalKind::CreateTokenCopy
                | ProposalKind::DestroyObjects => !casts,
            }
        }
        // The kinds that are named here are the only ones that stay on the
        // older path: a new kind of action is staged.
        Operation::ApplyAction { kind, .. } => {
            if *kind == ActionKind::CreateContinuousEffect {
                false
            } else if matches!(
                *kind,
                ActionKind::MayDrawCards
                    | ActionKind::DrawThenDiscardChosen
                    | ActionKind::DiscardHand
                    | ActionKind::DiscardHands
                    | ActionKind::DiscardChosen
                    | ActionKind::DiscardRandom
            ) {
                !apart
            } else {
                !(casts
                    && matches!(
                        *kind,
                        ActionKind::DestroyObject | ActionKind::DestroyObjects
                    ))
            }
        }
        operation => !matches!(
            operation,
            Operation::ConstInt { .. }
                | Operation::ConstBool { .. }
                | Operation::ConstDuration { .. }
                | Operation::ConstSubtype { .. }
                | Operation::LoadCapture { .. }
                | Operation::Capture { .. }
                | Operation::Query { .. }
                | Operation::ResolveRegion { .. }
                | Operation::Choose { .. }
                | Operation::Select { .. }
                | Operation::SelectMatching { .. }
                | Operation::CountMoves { .. }
                | Operation::AggregateObjects { .. }
                | Operation::AsObjectSet { .. }
                | Operation::AsTarget { .. }
                | Operation::ValidateTarget { .. }
                | Operation::CheckedSubtractFloorZero { .. }
                | Operation::CheckedAdd { .. }
                | Operation::CheckedSubtract { .. }
                | Operation::CheckedMultiply { .. }
                | Operation::CheckedDivide { .. }
                | Operation::CheckedNegate { .. }
                | Operation::IntegerFunction { .. }
                | Operation::CompareInt { .. }
                | Operation::Return
                | Operation::Fail { .. }
        ),
    }
}

/// CR 404.1, 607.2a, 608.2c. A later read of the record of exiled cards, or
/// of the top cards of a filtered graveyard, sees what an earlier move of the
/// resolution did. The cursor commits the move before the selection runs.
pub(super) fn reads_after_move(program: &Program) -> bool {
    use vizier_rules::{ActionKind, Operation, ProposalKind, SelectorKind};

    #[derive(Default)]
    struct Summary {
        reads: bool,
        moves: bool,
        reads_after_move: bool,
    }

    // Summarize every block once. Besides avoiding exponential work for
    // nested loops, this records that a later visit may read after an earlier
    // visit moved even when each visit reads before its own move.
    fn summarize(operations: &[Operation]) -> Summary {
        let mut total = Summary::default();
        for operation in operations {
            let step = match operation {
                Operation::Select {
                    selector:
                        SelectorKind::ObjectsExiledWithObject
                        | SelectorKind::TopObjectsOfSetInRegion
                        | SelectorKind::BottomObjectsInRegion
                        | SelectorKind::TopObjectsThroughMatch
                        | SelectorKind::TopObjectsThroughManaValue,
                    ..
                } => Summary {
                    reads: true,
                    ..Summary::default()
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    ..
                }
                | Operation::ApplyAction {
                    kind: ActionKind::TurnExiledCardsFaceUp,
                    ..
                } => Summary {
                    moves: true,
                    ..Summary::default()
                },
                Operation::If {
                    then_operations,
                    else_operations,
                    ..
                } => {
                    let yes = summarize(then_operations);
                    let no = summarize(else_operations);
                    Summary {
                        reads: yes.reads || no.reads,
                        moves: yes.moves || no.moves,
                        reads_after_move: yes.reads_after_move || no.reads_after_move,
                    }
                }
                Operation::ForEach {
                    operations,
                    maximum,
                    ..
                } if *maximum > 0 => {
                    let body = summarize(operations);
                    Summary {
                        reads: body.reads,
                        moves: body.moves,
                        reads_after_move: body.reads_after_move
                            || (*maximum > 1 && body.reads && body.moves),
                    }
                }
                Operation::Simultaneous { operations, .. } => summarize(operations),
                _ => Summary::default(),
            };
            total.reads_after_move |= step.reads_after_move || (total.moves && step.reads);
            total.reads |= step.reads;
            total.moves |= step.moves;
        }
        total
    }

    summarize(&program.operations).reads_after_move
}

#[cfg(test)]
#[path = "resolution_evaluation_history_count_tests.rs"]
mod history_count_tests;

#[cfg(test)]
mod win_tests {
    use super::*;
    use vizier_rules::{CONTINUATION_VERSION, IR_VERSION, Operation, ProgramKind};

    #[test]
    fn only_a_win_after_an_effect_commits_first() {
        let act = |kind| Operation::ApplyAction {
            kind,
            inputs: Vec::new(),
            continuation_slot: None,
            item_bound: 1,
        };
        let program = |operations| Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: std::collections::BTreeSet::new(),
            operations,
        };
        let win = act(ActionKind::WinGame);
        let other = act(ActionKind::ShuffleLibrary);
        assert!(wins_after_effect(&program(vec![
            other.clone(),
            win.clone()
        ])));
        assert!(!wins_after_effect(&program(vec![win, other])));
    }
}

#[cfg(test)]
mod loop_staging_tests {
    use super::reads_after_move;
    use vizier_rules::{
        CONTINUATION_VERSION, IR_VERSION, IterationAuthority, Operation, Program, ProgramKind,
        ProposalKind, Register, SelectorKind, ValueType,
    };

    fn program(operations: Vec<Operation>) -> Program {
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: std::collections::BTreeSet::new(),
            operations,
        }
    }

    fn read_top() -> Operation {
        Operation::Select {
            out: Register::new(3, ValueType::ObjectSet),
            selector: SelectorKind::TopObjectsThroughMatch,
            inputs: Vec::new(),
            maximum: 20,
        }
    }

    fn move_card() -> Operation {
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: Vec::new(),
        }
    }

    fn visits(maximum: u16, operations: Vec<Operation>) -> Operation {
        Operation::ForEach {
            collection: Register::new(1, ValueType::PlayerSet),
            item: Register::new(2, ValueType::Player),
            maximum,
            authority: IterationAuthority::FiniteCollection,
            operations,
        }
    }

    #[test]
    fn later_player_visit_reads_the_library_after_prior_move() {
        assert!(reads_after_move(&program(vec![visits(
            3,
            vec![read_top(), move_card()]
        )])));
        assert!(!reads_after_move(&program(vec![visits(
            1,
            vec![read_top(), move_card()]
        )])));
        assert!(!reads_after_move(&program(vec![visits(
            3,
            vec![read_top()]
        )])));
        assert!(reads_after_move(&program(vec![visits(
            1,
            vec![move_card(), read_top()]
        )])));
    }
}
