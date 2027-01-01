//! Check resolution continuation support at the program boundary.

use super::super::bindings::Scope;
use super::{
    ActionKind, ActionSuspension, Lowered, Lowering, NodeCapability, Operation, Program,
    ProgramAction, Resolution, ir,
};

/// The discover cursor replays this public optional-target move. Capture the
/// fixed limit before the move, as required by its deployed operand contract.
pub(super) fn optional_move_before_discover(
    program: &mut Program,
    targets: &[crate::TargetSpec],
    binding: super::super::bindings::TargetGroup,
) -> bool {
    use vizier_rules::{
        IterationAuthority, MAXIMUM_BOUNDED_ITEMS, ProposalKind, QueryKind, RegionKind,
        SelectorKind, ValueType,
    };
    let [target_spec] = targets else {
        return false;
    };
    if target_spec.minimum != 0 || target_spec.maximum != 1 || !program.captures.is_empty() {
        return false;
    }
    if target_spec.count_binding != crate::TargetCountBinding::Fixed
        || target_spec.chooser != crate::TargetChooser::AbilityController
        || !target_spec.distinct
    {
        return false;
    }
    let [ability, player] = program.parameters.as_slice() else {
        return false;
    };
    if ability.value_type != ValueType::Ability || player.value_type != ValueType::Player {
        return false;
    }
    let [
        Operation::ConstInt {
            out: group,
            value: 1,
        },
        Operation::Select {
            out: selected,
            selector: SelectorKind::LegalTargetsInGroup,
            inputs: selection,
            maximum: 1,
        },
        Operation::Select {
            out: objects,
            selector: SelectorKind::ObjectsFromTargets,
            inputs: projection,
            maximum: 1,
        },
        Operation::Simultaneous {
            maximum: 1,
            operations: batch,
        },
        constant @ Operation::ConstInt { out: amount, value },
        discover @ Operation::ApplyAction {
            kind: ActionKind::Discover,
            inputs,
            continuation_slot: Some(0),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    let [
        Operation::ForEach {
            collection,
            item,
            maximum: 1,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
    ] = batch.as_slice()
    else {
        return false;
    };
    let [
        Operation::AsTarget { out: target, input },
        owner_query @ Operation::Query {
            out: owner,
            kind: QueryKind::Owner,
            inputs: owners,
        },
        region @ Operation::ResolveRegion {
            out: hand,
            kind: RegionKind::Hand,
            owner: Some(hand_owner),
        },
        movement @ Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: move_inputs,
        },
    ] = operations.as_slice()
    else {
        return false;
    };
    if *selected != binding.targets
        || *objects != binding.objects
        || binding.maximum != 1
        || selection.as_slice() != [*ability, *group]
        || projection.as_slice() != [*selected]
        || collection != objects
        || input != item
        || target.value_type != ValueType::Target
        || owners.as_slice() != [*target]
        || owner != hand_owner
        || move_inputs.as_slice() != [*target, *hand, *player]
        || *value < 0
        || inputs.as_slice() != [*player, *amount]
    {
        return false;
    }
    program.operations = vec![
        constant.clone(),
        Operation::Select {
            out: *selected,
            selector: SelectorKind::LegalTargets,
            inputs: vec![*ability],
            maximum: 1,
        },
        Operation::ForEach {
            collection: *selected,
            item: *target,
            maximum: 1,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![owner_query.clone(), region.clone(), movement.clone()],
        },
        discover.clone(),
        Operation::Return,
    ];
    true
}

/// The deployed discover cursor rebuilds this prefix from target history.
/// Its limit must be captured before countering the very same target.
fn counter_then_discover(program: &Program) -> bool {
    use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, QueryKind, ValueType};
    let [target, player] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ValidateTarget {
            target: checked,
            target_spec: 1,
        },
        Operation::Query {
            out: amount,
            kind: QueryKind::TargetManaValue,
            inputs: query,
        },
        Operation::ApplyAction {
            kind: ActionKind::CounterStackObject,
            inputs: counter,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::Discover,
            inputs: discover,
            continuation_slot: Some(0),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.captures.is_empty()
        && target.value_type == ValueType::Target
        && player.value_type == ValueType::Player
        && amount.value_type == ValueType::Int
        && checked == target
        && query.as_slice() == [*target]
        && counter.as_slice() == [*target]
        && discover.as_slice() == [*player, *amount]
}

/// The engine cannot rebuild a decision at its place in the program.
const UNRESUMABLE: NodeCapability = NodeCapability::Engine("decision within a sequence");

/// The refusal of a program that waits and has no rebuild: the condition of
/// the shared rule that it does not meet.
fn gap(program: &Program) -> NodeCapability {
    use vizier_rules::choice_prefix::{StagedGap, staged_gap};
    let Some(gap) = staged_gap(program) else {
        return UNRESUMABLE;
    };
    NodeCapability::Engine(match gap {
        StagedGap::Action(ActionKind::Bolster) => "bolster within a sequence",
        StagedGap::Action(ActionKind::ManifestFromInspectedLibraryTop) => {
            "manifest dread within a sequence"
        }
        StagedGap::Action(ActionKind::RetargetStackObject) => "new targets within a sequence",
        StagedGap::Action(ActionKind::CopyTargetSpell) => "spell copy within a sequence",
        StagedGap::Action(ActionKind::CounterTargetUnlessControllerPays) => {
            "counter payment within a sequence"
        }
        StagedGap::Action(ActionKind::ChooseTappedState) => "tap or untap within a sequence",
        StagedGap::Action(ActionKind::SearchRegion) => "search within a sequence",
        StagedGap::Action(ActionKind::DiscardRandom) => "random discard within a sequence",
        StagedGap::Action(ActionKind::ReorderRegionTop) => "library order within a sequence",
        StagedGap::Action(_) => "action choice within a sequence",
        StagedGap::Loop => "decision inside a loop or a group",
        StagedGap::ChoiceShape => "choice of several values within a sequence",
        StagedGap::Position => "unnamed wait position",
        StagedGap::Stop => "decision after a possible end",
        StagedGap::CompletedCapture => "decision after a completed capture",
        StagedGap::DiscardRecord => "record of two discards",
        StagedGap::Parameter => "decision beside a target set",
        StagedGap::LaterTarget => "target validated after a decision",
        StagedGap::Definition => "value with two definitions across a decision",
        StagedGap::ChoiceOperand => "value that an earlier choice writes",
        StagedGap::BlockValue => "value from a completed block",
        StagedGap::ChangedController => "controller read before a control change",
        StagedGap::ValueType => "record of a value of this type",
        StagedGap::HiddenValue => "record of a hidden count",
        StagedGap::OneEffect => return UNRESUMABLE,
    })
}

/// Whether the refusal says that the program waits where no rebuild reaches.
pub(in crate::oracle_node) fn unresumable(capability: NodeCapability) -> bool {
    matches!(capability, NodeCapability::Engine(slot) if UNRESUMABLE_SLOTS.contains(&slot))
}

const UNRESUMABLE_SLOTS: [&str; 25] = [
    "decision within a sequence",
    "bolster within a sequence",
    "manifest dread within a sequence",
    "new targets within a sequence",
    "spell copy within a sequence",
    "counter payment within a sequence",
    "tap or untap within a sequence",
    "search within a sequence",
    "random discard within a sequence",
    "library order within a sequence",
    "action choice within a sequence",
    "decision inside a loop or a group",
    "choice of several values within a sequence",
    "unnamed wait position",
    "decision after a possible end",
    "decision after a completed capture",
    "record of two discards",
    "decision beside a target set",
    "target validated after a decision",
    "value with two definitions across a decision",
    "value that an earlier choice writes",
    "value from a completed block",
    "controller read before a control change",
    "record of a value of this type",
    "record of a hidden count",
];

/// The waits of a delayed ability's body. The ability resolves as any
/// triggered ability does (rule 603.7), so it waits where a triggered
/// ability can wait. A shape that only a rewrite of the program resumes is
/// refused with `rewritten`.
pub(in crate::oracle_node) fn delayed_waits(
    lowering: &mut Lowering,
    body: &ir::Program,
    program: &Program,
    awaits_cursor: bool,
    rewritten: NodeCapability,
) -> Lowered<()> {
    let mut resumed = program.clone();
    resumable(
        lowering,
        body,
        &mut resumed,
        Resolution::Triggered,
        false,
        false,
        false,
    )?;
    if resumed != *program {
        return Err(lowering.refuse("Program", body, rewritten));
    }
    payments_resume(lowering, body, program, false)?;
    tests_resume(lowering, body, program, false, awaits_cursor)
}

/// Whether an effect can follow a discover: a later instruction of its block
/// or of a block around it, or a later visit of a loop. Only the result-bearing
/// action supports a deterministic continuation after the cast or hand move.
fn discover_is_followed(program: &Program) -> bool {
    use vizier_rules::choice_prefix::{ChoicePosition, read_only};
    let discovers = |operation: &Operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::Discover,
                ..
            }
        )
    };
    ChoicePosition::find(&program.operations, &discovers).is_some_and(|found| {
        found.iter().any(|position| {
            let Some(blocks) = position.blocks(program) else {
                return true;
            };
            let indices = position.branches.iter().map(|(index, _)| *index);
            position.in_loop()
                || blocks
                    .iter()
                    .zip(indices.chain([position.at]))
                    .any(|(block, at)| {
                        block.iter().skip(at + 1).any(|operation| {
                            !read_only(operation) && !matches!(operation, Operation::Return)
                        })
                    })
        })
    })
}

/// The engine resumes an action that waits for a player decision only when
/// that action is the program's one effect, or when the program has one of
/// the shapes below. A sequence around such an action is refused until
/// resolution continues a sequence after the decision.
pub(super) fn resumable(
    lowering: &mut Lowering,
    body: &ir::Program,
    program: &mut Program,
    resolution: Resolution,
    complete_library_search: bool,
    staged_tail: bool,
    transferred: bool,
) -> Lowered<()> {
    if program
        .required_capabilities
        .contains(&vizier_rules::Capability::CoreAction(
            ActionKind::DiscoverWithResult,
        ))
        && (!vizier_content_magic::is_staged_discover_program(program)
            || vizier_rules::choice_prefix::waiting_positions(program)
                .is_none_or(|positions| positions.len() != 1))
    {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("discover result beside another wait"),
        ));
    }
    if discover_is_followed(program) {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("effect after a discover"),
        ));
    }
    if resolution == Resolution::Spell && super::super::consultation::deployed(program) {
        return Ok(());
    }
    // Cipher resumes after the preceding effects have committed. Validate
    // that prefix under the same continuation rules as a standalone body.
    if resolution == Resolution::Spell
        && let Some(mut prefix) =
            vizier_content_magic::cipher_program::decode_encoding_prefix(program)
    {
        let original = prefix.clone();
        resumable(
            lowering,
            body,
            &mut prefix,
            resolution,
            complete_library_search,
            staged_tail,
            transferred,
        )?;
        if prefix != original {
            return Err(lowering.refuse(
                "Program",
                body,
                NodeCapability::Engine("cipher prefix staging"),
            ));
        }
        return Ok(());
    }
    if resolution == Resolution::Spell && crate::compiler_tap_state_draw::stage_draw(program) {
        return Ok(());
    }
    // The Learn continuation rebuilds a prefix without applying its
    // proposals. No earlier decision or suspending action may be skipped.
    if resolution == Resolution::Spell
        && let Some(prefix) = vizier_content_magic::decode_learn_suffix(program)
        && !prefix.operations.iter().any(has_choice)
        && vizier_rules::inspect_invocations(&prefix)
            .actions
            .iter()
            .all(|action| {
                matches!(
                    action
                        .kind
                        .invocation_suspension(action.integer_inputs.len()),
                    ActionSuspension::Never
                )
            })
    {
        return Ok(());
    }
    // This continuation resumes after selecting and sacrificing the batch,
    // then reads the committed sacrifice count for the shortfall branch.
    if resolution == Resolution::Triggered {
        let mut expected = crate::compiler_effects::sacrifice_objects_or_lose_program();
        expected.kind = program.kind;
        if *program == expected {
            return Ok(());
        }
    }
    let invocations = vizier_rules::inspect_invocations(program);
    let suspends = invocations.actions.iter().any(|action| {
        !matches!(
            action
                .kind
                .invocation_suspension(action.integer_inputs.len()),
            ActionSuspension::Never
        )
    });
    // A yes-or-no answer also needs a supported continuation. The discard
    // procedure has a deployed cursor for its complete typed program.
    // A loop that gathers the players who accept holds their answers inside
    // its block, where `has_choice` does not look. A loop that only collects
    // a set of players asks nothing, so it has no answer to keep.
    let answers = program.operations.iter().any(has_choice)
        || program.operations.iter().any(asks_in_block)
            && program
                .captures
                .iter()
                .any(|capture| vizier_rules::choice_prefix::gathered_capture(capture.tag))
            && !vizier_rules::choice_prefix::waiting_positions(program)
                .is_some_and(|positions| positions.is_empty());
    if answers && !vizier_rules::choice_prefix::staged_sequence(program) {
        return Err(lowering.refuse("Program", body, gap(program)));
    }
    let kinds = action_kinds(program);
    // A rebuild cannot recover a die result, so a later decision must be one
    // that the staged sequence rule accepts. Each number of a roll is loaded
    // as the die is rolled, and a pause keeps the loaded registers.
    if (kinds.contains(&ActionKind::RollDie)
        || kinds.contains(&ActionKind::RollDice)
        || kinds.contains(&ActionKind::RollKeepHighest)
        || kinds.contains(&ActionKind::FlipCoins)
        || kinds.contains(&ActionKind::FlipCalledCoins)
        || kinds.contains(&ActionKind::FlipUntilLoss))
        && (answers || suspends)
        && !vizier_rules::choice_prefix::staged_sequence(program)
    {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("decision after a random result"),
        ));
    }
    let beside_retarget =
        resolution == Resolution::Spell && vizier_rules::choice_prefix::beside_retarget(program);
    if suspends
        && !invocations.actions_are_isolated
        && !vizier_content_magic::casualty::is_marked_copy_program(program)
        && !beside_retarget
        && !vizier_rules::choice_prefix::one_effect(program)
        && !vizier_rules::choice_prefix::staged_sequence(program)
    {
        // Programs that an engine procedure of their own resumes. Each one is
        // here until the shared rule covers it.
        let staged_spell = resolution == Resolution::Spell
            && (counter_then_discover(program)
                || super::super::flow::waterbend_staged(program)
                || super::super::keyword_action::connive_subset_program(program)
                || vizier_content_magic::sequence_staging::bolster_after_life_gain(program)
                    .is_some());
        let staged_trigger = resolution == Resolution::Triggered
            && vizier_content_magic::decode_blight(program).is_some();
        let resumable = staged_spell
            || staged_trigger
            || super::super::library_decisions::deployed_program(program, resolution)
            || one_source_choice(program)
            || staged_tail
            || is_library_search(program, resolution)
            || complete_library_search;
        if !resumable {
            return Err(lowering.refuse("Program", body, gap(program)));
        }
    }
    let attached_shuffle = resolution == Resolution::Activated
        && *program == crate::compiler_ordered_zones::attached_library::lower_program();
    if kinds.contains(&ActionKind::ShuffleLibrary)
        // A program that asks nothing is not rebuilt, unless a card that it
        // puts onto the battlefield asks a choice as it enters.
        && (answers || suspends || reaches_the_battlefield(program))
        && !kinds.contains(&ActionKind::MoveHandsToLibraries)
        && !invocations.actions_are_isolated
        && !is_library_search(program, resolution)
        && !complete_library_search
        && !attached_shuffle
        && !super::super::movement::library::resumable_shuffle(program)
        && !super::super::movement::library::moves_then_shuffles(program)
        && !super::super::movement::library::commits_in_order(program)
        && !vizier_rules::choice_prefix::staged_sequence(program)
        && !transferred
    {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("shuffle within a sequence"),
        ));
    }
    Ok(())
}

/// The choice of a damage source is a request of the resolution cursor, which
/// keeps the chosen source and runs the later instructions (rule 609.7). The
/// program waits at no other place. Work is linear in the program.
fn one_source_choice(program: &Program) -> bool {
    let mut suspending = vizier_rules::inspect_invocations(program)
        .actions
        .into_iter()
        .filter(|action| {
            !matches!(
                action
                    .kind
                    .invocation_suspension(action.integer_inputs.len()),
                ActionSuspension::Never
            )
        });
    let only = suspending
        .next()
        .is_some_and(|action| action.kind == ActionKind::ChooseDamageSource)
        && suspending.next().is_none();
    only && program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ChooseDamageSource,
                ..
            }
        )
    })
}

pub(super) fn validate_branch_decisions(
    lowering: &mut Lowering,
    body: &ir::Program,
    program: &Program,
) -> Lowered<()> {
    if vizier_rules::choice_prefix::staged_sequence(program) {
        return Ok(());
    }
    if branch_discard(&program.operations) || branch_reorder(&program.operations) {
        return Err(lowering.refuse("Program", body, gap(program)));
    }
    Ok(())
}

fn branch_discard(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            [then_operations, else_operations]
                .into_iter()
                .any(|branch| {
                    branch.iter().any(|operation| {
                        matches!(
                            operation,
                            Operation::ApplyAction {
                                kind: ActionKind::DiscardChosen,
                                ..
                            }
                        )
                    }) || branch_discard(branch)
                })
        } else {
            false
        }
    })
}

fn branch_reorder(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            [then_operations, else_operations]
                .into_iter()
                .any(|branch| {
                    branch.iter().any(|operation| {
                        matches!(
                            operation,
                            Operation::ApplyAction {
                                kind: ActionKind::ReorderRegionTop,
                                ..
                            }
                        )
                    }) || branch_reorder(branch)
                })
        } else {
            false
        }
    })
}

/// Whether the body after a payment is planned as one complete effect list.
/// The engine runs the paid body of a triggered or activated ability through
/// the instruction evaluator, as it runs a body with no payment, unless the
/// payment repeats or an unpaid cost has a program too.
pub(super) fn plans_paid_body(scope: &Scope) -> bool {
    scope.payment.as_ref().is_some_and(|payment| {
        !matches!(
            scope.resolution,
            Resolution::Triggered | Resolution::Activated
        ) || scope.payment_alternate.is_some()
            || !matches!(payment.repetition, crate::ResolutionPaymentRepetition::Once)
    })
}

/// A test of an object that follows an effect needs the instruction
/// evaluator (`choice_prefix::tests_after_effect`), and so does the batch of
/// several players among effects (`batch_among_effects`). A resolution with a
/// procedure of its own, and an action that only takes a complete effect
/// list, do not run through it. The engine's `supports_actions` and its
/// whole-effect owners name the same actions.
pub(super) fn tests_resume(
    lowering: &mut Lowering,
    body: &ir::Program,
    program: &Program,
    separate: bool,
    awaits_cursor: bool,
) -> Lowered<()> {
    let batch = vizier_rules::choice_prefix::batch_among_effects(program);
    if !(batch
        || vizier_rules::choice_prefix::tests_after_effect(program)
        || vizier_rules::choice_prefix::reads_fact_after_change(program)
        || awaits_cursor)
        || !separate && !action_kinds(program).into_iter().any(takes_every_effect)
    {
        return Ok(());
    }
    let gap = if batch {
        "one batch of several players beside another procedure"
    } else if awaits_cursor {
        "set read after an effect beside another procedure"
    } else {
        "object test after an effect beside another procedure"
    };
    Err(lowering.refuse("Program", body, NodeCapability::Engine(gap)))
}

/// A random discard that follows a draw or a move
/// (`choice_prefix::random_discard_follows_change`) needs the instruction
/// evaluator too.
pub(super) fn random_discard_resumes(
    lowering: &mut Lowering,
    body: &ir::Program,
    program: &Program,
    separate: bool,
) -> Lowered<()> {
    if !vizier_rules::choice_prefix::random_discard_follows_change(program)
        || !separate && !action_kinds(program).into_iter().any(takes_every_effect)
    {
        return Ok(());
    }
    Err(lowering.refuse(
        "Program",
        body,
        NodeCapability::Engine("random discard after a draw or move"),
    ))
}

fn takes_every_effect(kind: ActionKind) -> bool {
    matches!(
        kind,
        ActionKind::MayDrawCards
            | ActionKind::MayBecomeCopyOfTarget
            | ActionKind::MayMoveObject
            | ActionKind::MayAttachObject
            | ActionKind::GraveyardAttachmentChoice
            | ActionKind::ChooseAndDestroyOneObject
            | ActionKind::PartitionDefendersAndRestrictBlocks
            | ActionKind::LoseLifeDiscardAndSacrificeFraction
            | ActionKind::ControlPlayerToPlayChosenHandCard
            | ActionKind::EqualizeLandHandCreatureCounts
            | ActionKind::MoveTargetsToRegionInChosenOrder
            | ActionKind::OrderRegionCardsIntoRegion
            | ActionKind::RepeatedRegionCardChoiceWithOptionalManaPayment
            | ActionKind::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount
            | ActionKind::ForceLandManaAbilitiesAndTransferPool
            | ActionKind::CopyTargetSpell
            | ActionKind::CopyStackObjectForEach
            | ActionKind::RetargetStackObject
            | ActionKind::AttachTargetToTarget
            | ActionKind::DetachSource
            | ActionKind::ChooseTappedState
            | ActionKind::MoveAttachedObject
            | ActionKind::ReversibleAuraForm
            | ActionKind::MayCastCreatureCardFaceDown
            | ActionKind::RelocateAttachedObjectWithTapState
            | ActionKind::TargetHandDiscardByChooser
            | ActionKind::TargetHandOptionalNonlandDiscardByChooser
    )
}

/// The engine waits at a payment, and rebuilds the wait, only in a program
/// that `staged_sequence` admits. Every frame reads this rule.
pub(super) fn payments_resume(
    lowering: &mut Lowering,
    body: &ir::Program,
    program: &Program,
    optional_resolution: bool,
) -> Lowered<()> {
    if !program.operations.iter().any(pays) {
        return Ok(());
    }
    let capability = if optional_resolution {
        NodeCapability::Engine("nested decision")
    } else if vizier_rules::choice_prefix::staged_sequence(program) {
        return Ok(());
    } else {
        gap(program)
    };
    Err(lowering.refuse("Program", body, capability))
}

fn pays(operation: &Operation) -> bool {
    if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        return then_operations.iter().chain(else_operations).any(pays);
    }
    if let Operation::ForEach { operations, .. }
    | Operation::Simultaneous { operations, .. }
    | Operation::ProposeZoneMoveThen { operations, .. } = operation
    {
        return operations.iter().any(pays);
    }
    matches!(operation, Operation::PayCost { .. })
}

/// Whether an operation or a block inside it asks a player to choose.
pub(in crate::oracle_node) fn has_choice(operation: &Operation) -> bool {
    if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        return then_operations
            .iter()
            .chain(else_operations)
            .any(has_choice);
    }
    matches!(
        operation,
        Operation::Choose { .. } | Operation::PayCost { .. } | Operation::ChooseOutsideCard { .. }
    )
}

/// Whether the operation, or a block of a loop or a group in it, asks a player
/// for a value. Work is linear in the program.
fn asks_in_block(operation: &Operation) -> bool {
    if let Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } =
        operation
    {
        return operations.iter().any(asks_in_block);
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
            .any(asks_in_block);
    }
    has_choice(operation)
}

/// Whether any block of the program names the battlefield as a region. Work
/// is linear in the program.
fn reaches_the_battlefield(program: &Program) -> bool {
    let mut blocks = vec![program.operations.as_slice()];
    while let Some(block) = blocks.pop() {
        for operation in block {
            if matches!(
                operation,
                Operation::ResolveRegion {
                    kind: vizier_rules::RegionKind::Battlefield,
                    ..
                }
            ) {
                return true;
            }
            blocks.extend(vizier_rules::register_flow::blocks(operation));
        }
    }
    false
}

/// The conditional discard and draw, optional or not (rules 701.9 and
/// 118.12): the engine decodes and resumes these two canonical programs, so
/// the decisions they hold are not a sequence it cannot resume.
/// The kinds of the actions the program invokes, in order.
pub(super) fn action_kinds(program: &Program) -> Vec<ActionKind> {
    vizier_rules::inspect_invocations(program)
        .actions
        .iter()
        .map(|action| action.kind)
        .collect()
}

/// The program of one library search (rules 701.23, 701.24): the search,
/// which waits for the player's choice, and the shuffle that follows it,
/// with nothing else. The engine resumes this shape of a spell as one
/// effect, and the ability's resolution choice names the cards the search
/// may find.
fn is_library_search(program: &Program, resolution: Resolution) -> bool {
    // A spell's search, or a trigger's optional search of the same shape,
    // which the search owner admits only for the basic land it may find.
    if !matches!(resolution, Resolution::Spell | Resolution::Triggered) {
        return false;
    }
    let mut kinds = Vec::new();
    for operation in &program.operations {
        if let Operation::ApplyAction { kind, .. } = operation {
            kinds.push(*kind);
        } else if !matches!(
            operation,
            Operation::ResolveRegion { .. }
                | Operation::ConstInt { .. }
                | Operation::ConstBool { .. }
                | Operation::Return
        ) {
            return false;
        }
    }
    matches!(
        kinds.as_slice(),
        [
            ActionKind::SearchRegion | ActionKind::SearchBasicLandToBattlefield,
            ActionKind::ShuffleLibrary
        ]
    )
}

#[cfg(test)]
mod counter_guard_tests {
    use super::*;
    use crate::oracle_node::CompilePath;

    /// A casting fact guards a scry. The general rule rebuilds it: the
    /// position in the branch proves the condition.
    #[test]
    fn a_conditional_scry_is_a_staged_sequence() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for text in [
            "Adamant — If at least three blue mana was spent to cast this spell, scry 3.",
            "Adamant — If at least three red mana was spent to cast this spell, scry 2.",
        ] {
            let source = crate::oracle_node::tests::probe_source("Sorcery", text);
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(
                path,
                CompilePath::Node,
                "{:?}",
                compiler.audit_nodes(&source)
            );
            let card = result.unwrap();
            let program = &card.abilities[0].program;
            assert!(
                vizier_rules::choice_prefix::staged_sequence(program),
                "{program:?}"
            );
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        }
        // The answer to the condition is part of the position that waits.
        let branch = crate::oracle_node::tests::probe_source(
            "Sorcery",
            "Addendum — If you cast this spell during your main phase, scry 3.",
        );
        let (_, result) = compiler.compile_with_path(&branch, &rules);
        assert!(vizier_rules::choice_prefix::staged_sequence(
            &result.unwrap().abilities[0].program
        ));
    }

    #[test]
    fn discover_result_binds_presence_and_exile_value() {
        use vizier_rules::{
            DISCOVERED_CARD_CAPTURE, DISCOVERED_MANA_VALUE_CAPTURE, NativeRegistry, ProposalKind,
            verify,
        };

        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = crate::oracle_node::tests::probe_source(
            "Sorcery",
            "Discover 10. If the discovered card's mana value is less than 10, create a number of tapped Treasure tokens equal to the difference.",
        );
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let program = &card.abilities[0].program;
        assert!(vizier_content_magic::is_staged_discover_program(program));
        verify(program, &NativeRegistry::default()).unwrap();
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::DiscoverWithResult,
                continuation_slot: Some(0),
                ..
            }
        )));
        let Some(guard) = program.operations.iter().find_map(|op| {
            if let Operation::LoadCapture {
                out,
                capture_tag: DISCOVERED_CARD_CAPTURE,
            } = op
            {
                Some(out)
            } else {
                None
            }
        }) else {
            panic!("missing discovered-card condition");
        };
        let branch = program
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::If {
                    condition,
                    then_operations,
                    else_operations,
                } = op
                    && condition == guard
                    && else_operations.is_empty()
                {
                    Some(then_operations)
                } else {
                    None
                }
            })
            .expect("only a hit performs the dependent instruction");
        assert!(branch.iter().any(|op| matches!(
            op,
            Operation::LoadCapture {
                capture_tag: DISCOVERED_MANA_VALUE_CAPTURE,
                ..
            }
        )));
        assert!(branch.iter().any(|op| matches!(
            op,
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                ..
            }
        )));
        for tag in [DISCOVERED_CARD_CAPTURE, DISCOVERED_MANA_VALUE_CAPTURE] {
            let mut missing = program.clone();
            missing.captures.retain(|capture| capture.tag != tag);
            assert!(verify(&missing, &NativeRegistry::default()).is_err());
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn optional_graveyard_return_then_discover_compiles_and_links() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = crate::oracle_node::tests::probe_source(
            "Sorcery",
            "Return up to one target permanent card from your graveyard to your hand. Discover 4.",
        );
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let ability = &card.abilities[0];
        assert_eq!(ability.spec.targets.len(), 1);
        assert_eq!(
            (
                ability.spec.targets[0].minimum,
                ability.spec.targets[0].maximum
            ),
            (0, 1)
        );
        let [
            Operation::ConstInt {
                out: amount,
                value: 4,
            },
            Operation::Select {
                out: selected,
                selector: vizier_rules::SelectorKind::LegalTargets,
                maximum: 1,
                ..
            },
            Operation::ForEach {
                collection,
                maximum: 1,
                operations,
                ..
            },
            Operation::ApplyAction {
                kind: ActionKind::Discover,
                inputs,
                continuation_slot: Some(0),
                ..
            },
            Operation::Return,
        ] = ability.program.operations.as_slice()
        else {
            panic!("{:?}", ability.program);
        };
        assert_eq!(selected, collection);
        assert_eq!(inputs[1], *amount);
        assert!(operations.iter().any(|op| matches!(
            op,
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::ZoneMove,
                ..
            }
        )));
        // Reconstruct the producer's typed group representation and check
        // that a different binding or target count cannot claim this cursor.
        let Operation::ForEach {
            item, operations, ..
        } = &ability.program.operations[2]
        else {
            unreachable!()
        };
        let ability_parameter = ability.program.parameters[0];
        let group = vizier_rules::Register::new(100, vizier_rules::ValueType::Int);
        let objects = vizier_rules::Register::new(101, vizier_rules::ValueType::ObjectSet);
        let object = vizier_rules::Register::new(102, vizier_rules::ValueType::Object);
        let mut nested = vec![Operation::AsTarget {
            out: *item,
            input: object,
        }];
        nested.extend(operations.clone());
        let mut original = ability.program.clone();
        original.operations = vec![
            Operation::ConstInt {
                out: group,
                value: 1,
            },
            Operation::Select {
                out: *selected,
                selector: vizier_rules::SelectorKind::LegalTargetsInGroup,
                inputs: vec![ability_parameter, group],
                maximum: 1,
            },
            Operation::Select {
                out: objects,
                selector: vizier_rules::SelectorKind::ObjectsFromTargets,
                inputs: vec![*selected],
                maximum: 1,
            },
            Operation::Simultaneous {
                maximum: 1,
                operations: vec![Operation::ForEach {
                    collection: objects,
                    item: object,
                    maximum: 1,
                    authority: vizier_rules::IterationAuthority::FiniteCollection,
                    operations: nested,
                }],
            },
            ability.program.operations[0].clone(),
            ability.program.operations[3].clone(),
            Operation::Return,
        ];
        let binding = super::super::super::bindings::TargetGroup {
            targets: *selected,
            objects,
            maximum: 1,
            permanent: false,
        };
        let mut valid = original.clone();
        assert!(optional_move_before_discover(
            &mut valid,
            &ability.spec.targets,
            binding
        ));
        let mut wrong_binding = binding;
        wrong_binding.objects = object;
        assert!(!optional_move_before_discover(
            &mut original.clone(),
            &ability.spec.targets,
            wrong_binding
        ));
        let mut wrong_targets = ability.spec.targets.clone();
        wrong_targets[0].minimum = 1;
        assert!(!optional_move_before_discover(
            &mut original,
            &wrong_targets,
            binding
        ));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    /// The instructions after a counter payment make it an ordinary payment
    /// of the program, which the staged sequence rule rebuilds.
    #[test]
    fn a_counter_payment_before_an_instruction_is_paid_in_the_program() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for text in [
            "Counter target spell unless its controller pays {2}.\nSuspect up to one target creature. (A suspected creature has menace and can't block.)",
            "Counter target spell unless its controller pays {3}.\nSpell mastery \u{2014} If there are two or more instant and/or sorcery cards in your graveyard, scry 2.",
            "Counter target spell unless its controller pays {1}.\nDraw a card at the beginning of the next turn's upkeep.",
        ] {
            let source = crate::oracle_node::tests::probe_source("Instant", text);
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(
                path,
                CompilePath::Node,
                "{:?}",
                compiler.audit_nodes(&source)
            );
            let card = result.unwrap();
            let program = &card.abilities[0].program;
            assert!(
                vizier_rules::choice_prefix::staged_sequence(program),
                "{program:?}"
            );
            assert!(
                !action_kinds(program).contains(&ActionKind::CounterTargetUnlessControllerPays)
            );
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        }
    }

    #[test]
    fn counter_spell_mana_value_then_discover_compiles_and_links() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = crate::oracle_node::tests::probe_source(
            "Instant",
            "Counter target artifact or creature spell. Discover X, where X is that spell's mana value.",
        );
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let program = &card.abilities[0].program;
        assert!(counter_then_discover(program), "{program:?}");
        assert_eq!(card.abilities[0].spec.targets.len(), 1);
        let mut invalid = program.clone();
        if let Some(Operation::Query { inputs, .. }) = invalid
            .operations
            .iter_mut()
            .find(|op| matches!(op, Operation::Query { .. }))
        {
            inputs.clear();
        }
        assert!(!counter_then_discover(&invalid));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[cfg(test)]
mod target_selection_continuation_tests {
    use super::*;
    use vizier_rules::{
        CaptureKind, CaptureSpec, ChoosingPlayers, IntegerComparison, IterationAuthority,
        MAXIMUM_BOUNDED_ITEMS, ProgramKind, ProposalKind, QueryKind, Register,
        SELECTED_OBJECTS_CAPTURE, SelectorKind, UNSELECTED_OBJECTS_CAPTURE, ValueType,
        choice_prefix::{self, StagedGap},
    };

    // Model the shared target-choice emitter contract to exercise the
    // continuation without constructing a game state.
    fn selection_program() -> Program {
        let reg = Register::new;
        let ability = reg(0, ValueType::Ability);
        let controller = reg(1, ValueType::Player);
        let group = reg(2, ValueType::Int);
        let targets = reg(3, ValueType::TargetSet);
        let candidates = reg(4, ValueType::ObjectSet);
        let relation = reg(5, ValueType::Int);
        let one = reg(6, ValueType::Int);
        let hands = reg(7, ValueType::Int);
        let selected = reg(8, ValueType::ObjectSet);
        let unselected = reg(9, ValueType::ObjectSet);
        let size = reg(10, ValueType::Int);
        let exactly_one = reg(11, ValueType::Bool);
        let object = reg(12, ValueType::Object);
        let counter = reg(13, ValueType::Int);
        let target = reg(14, ValueType::Target);
        let captures = [SELECTED_OBJECTS_CAPTURE, UNSELECTED_OBJECTS_CAPTURE]
            .into_iter()
            .map(|tag| CaptureSpec {
                tag,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::ObjectSet,
            })
            .collect();
        Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![ability, controller],
            captures,
            required_capabilities: std::collections::BTreeSet::default(),
            operations: vec![
                Operation::ConstInt {
                    out: group,
                    value: 1,
                },
                Operation::Select {
                    out: targets,
                    selector: SelectorKind::LegalTargetsInGroup,
                    inputs: vec![ability, group],
                    maximum: 2,
                },
                Operation::Select {
                    out: candidates,
                    selector: SelectorKind::ObjectsFromTargets,
                    inputs: vec![targets],
                    maximum: 2,
                },
                Operation::ConstInt {
                    out: relation,
                    value: ChoosingPlayers::All.operand(),
                },
                Operation::ConstInt { out: one, value: 1 },
                Operation::ConstInt {
                    out: hands,
                    value: 0,
                },
                Operation::ApplyAction {
                    kind: ActionKind::PlayersObjectSelection,
                    inputs: vec![controller, relation, candidates, one, one, hands],
                    continuation_slot: Some(0),
                    item_bound: MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::LoadCapture {
                    out: selected,
                    capture_tag: SELECTED_OBJECTS_CAPTURE,
                },
                Operation::LoadCapture {
                    out: unselected,
                    capture_tag: UNSELECTED_OBJECTS_CAPTURE,
                },
                Operation::Query {
                    out: size,
                    kind: QueryKind::ObjectSetSize,
                    inputs: vec![selected],
                },
                Operation::CompareInt {
                    out: exactly_one,
                    left: size,
                    right: one,
                    comparison: IntegerComparison::Equal,
                },
                Operation::If {
                    condition: exactly_one,
                    then_operations: vec![
                        Operation::ApplyAction {
                            kind: ActionKind::BatchSacrifice,
                            inputs: vec![selected],
                            continuation_slot: None,
                            item_bound: MAXIMUM_BOUNDED_ITEMS,
                        },
                        Operation::ConstInt {
                            out: counter,
                            value: vizier_rules::CounterKind::MinusOneMinusOne.runtime_tag(),
                        },
                        Operation::ForEach {
                            collection: unselected,
                            item: object,
                            maximum: 2,
                            authority: IterationAuthority::FiniteCollection,
                            operations: vec![
                                Operation::AsTarget {
                                    out: target,
                                    input: object,
                                },
                                Operation::ProposeEvent {
                                    kind: ProposalKind::CounterChange,
                                    inputs: vec![target, counter, one],
                                },
                            ],
                        },
                    ],
                    else_operations: vec![],
                },
                Operation::Return,
            ],
        }
    }

    #[test]
    fn target_selection_rebuilds_the_domain_and_both_choice_captures() {
        let program = selection_program();
        assert!(choice_prefix::staged_sequence(&program));
        let positions = choice_prefix::waiting_positions(&program).unwrap();
        assert_eq!(positions.len(), 1);
        let choice = choice_prefix::staged_choice(&program, &positions[0]).unwrap();
        for index in [0, 1, 2] {
            assert!(choice.replay[0].contains(&index));
        }
        for tag in [SELECTED_OBJECTS_CAPTURE, UNSELECTED_OBJECTS_CAPTURE] {
            assert!(choice.overwritten.iter().any(|capture| capture.tag == tag));
        }
    }

    #[test]
    fn target_set_parameter_is_not_admitted_as_a_rebuilt_domain() {
        let mut program = selection_program();
        let target_set = Register::new(3, ValueType::TargetSet);
        program.operations.remove(1);
        program.parameters.push(target_set);
        assert_eq!(
            choice_prefix::staged_gap(&program),
            Some(StagedGap::Parameter)
        );
    }
}
