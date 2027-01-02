//! Owner of the control flow of a body: `Instruction::If`, `Instruction::Optional`
//! and the payments they test.
//!
//! Rule 608.2c: the controller follows the instructions in order. Rules
//! 118.12 and 118.12a: "unless" and "if you do" test whether a cost was
//! paid. The engine resumes a program after a player decision only when
//! the decision is the program's one effect or the program is one of the
//! canonical shapes it decodes, so a decision lowers only to those shapes.

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;

use crate::gather::Gather as _;

pub(super) use source_counter::{positive_source_counter, sacrifices_emptied_source};
#[path = "flow_optional.rs"]
mod optional;
pub(super) use optional::copies_observed;
#[path = "flow_payment_forms.rs"]
mod payment_forms;
use payment_forms::{
    CounterAmount, counter_unless_pays, discard_then_draw, emit_discard_then_draw,
};
#[path = "flow_source_counter.rs"]
mod source_counter;
use vizier_rules::{
    ActionKind, ActionSuspension, Capability, DecisionKind, IntegerComparison,
    MAXIMUM_BOUNDED_ITEMS, Operation, ProgramAction, ProposalKind, QueryKind, Register,
    SelectorKind, ValueType,
};

use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability, PathStep};
use super::{body, branch_guard, condition_leaf, objects, values};

#[path = "accepted_payment.rs"]
pub(super) mod accepted_payment;
pub(super) use accepted_payment::{once_each_turn, once_each_turn_copy, possible};
#[path = "attached_payment.rs"]
mod attached;
#[path = "inspection_payment.rs"]
pub(super) mod inspection;
#[path = "life_difference.rs"]
mod life_difference;

#[path = "ante_payment.rs"]
pub(super) mod ante_payment;
#[path = "exile_payment.rs"]
pub(super) mod exile_payment;
#[path = "ownership.rs"]
pub(super) mod ownership;

#[cfg(test)]
#[path = "card_copy_cast_tests.rs"]
mod card_copy_cast_tests;
#[path = "conversion_payment.rs"]
mod conversion_payment;
#[path = "payment.rs"]
pub(super) mod payment;
#[path = "payment_distributed_counters.rs"]
mod payment_distributed_counters;
#[path = "payment_targets.rs"]
pub(super) mod payment_targets;

/// A conditional consumes the exact performed-sacrifice receipt. The branch
/// action is checked separately from the predicate and from its producer.
fn damage_sacrifice_shortfall(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    receipt: u32,
) -> Lowered<()> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("sacrifice shortfall"),
        )
    };
    let ir::Instruction::If {
        condition,
        then,
        otherwise,
    } = instruction
    else {
        return Err(invalid(lowering));
    };
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Less,
                value: ir::Expr::EventAmount,
            },
    } = condition
    else {
        return Err(invalid(lowering));
    };
    if !matches!(objects.as_ref(), ir::ObjectSet::Transition {
        result, phase: ir::ObjectPhase::Before,
    } if result.0 == receipt)
        || !otherwise.instructions.is_empty()
        || !scope.final_step
    {
        return Err(invalid(lowering));
    }
    let [ir::Instruction::Effect { operation, .. }] = then.instructions.as_slice() else {
        return Err(invalid(lowering));
    };
    if !super::operation::controller_loses_game(operation) {
        return Err(invalid(lowering));
    }
    scope.controller();
    values::lower_int(lowering, scope, &ir::Expr::EventAmount)?;
    if !scope
        .emitter
        .emit_sole_program(crate::compiler_effects::sacrifice_objects_or_lose_program())
    {
        return Err(invalid(lowering));
    }
    Ok(())
}

/// The first of two instructions keeps the counter choice for the second.
fn selected_counter_payment(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::PayCost {
                player,
                cost,
                optional,
            },
    } = instruction
    else {
        return None;
    };
    if !payment::selected_counter_cost(cost) {
        return None;
    }
    let valid = *optional
        && matches!(player, ir::PlayerRef::EventSubject)
        && scope.resolution == Resolution::Triggered
        && matches!(scope.event_player, super::bindings::EventPlayer::EntryActor)
        && scope.extent == Extent::Whole
        && scope.emitter.body_is_empty()
        && scope.counter_payment.is_none();
    if !valid {
        return Some(Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Slot("selected counter payment"),
        )));
    }
    scope.counter_payment = Some(result.0);
    Some(Ok(()))
}

/// Lower the instruction at `index` of `instructions`. Returns how many
/// instructions it consumed: a payment and the instruction that tests it
/// lower together.
pub fn lower_at(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instructions: &[ir::Instruction],
    index: usize,
) -> (usize, Lowered<()>) {
    if let Some(paying) = super::forage::rewrite(instructions, index) {
        let added = paying.len() - instructions.len();
        let (taken, result) = lower_at(lowering, scope, &paying, index);
        return (taken.saturating_sub(added).max(1), result);
    }
    if let Some(gain) = super::exiled_card::gained_if_lacking(&instructions[index]) {
        let mut gaining = instructions.to_vec();
        gaining[index] = gain;
        return lower_at(lowering, scope, &gaining, index);
    }
    // "When you do" after a payment is the test that payment needs.
    if let Some(paired) = super::reflexive::payment_test(instructions, index) {
        return lower_at(lowering, scope, &paired, index);
    }
    let instruction = &instructions[index];
    if let Some(result) = conversion_payment::conversion(lowering, scope, instruction) {
        return (1, result);
    }
    if let Some(result) = library_branch(lowering, scope, instruction) {
        return (1, result);
    }
    if let Some(result) = super::alternate_top::branch(lowering, scope, instruction) {
        return (1, result);
    }
    if scope.attached_artifact_copy.take().is_some() {
        let result = artifact_copy_condition(lowering, scope, instruction);
        return (1, result);
    }
    let next = instructions.get(index + 1);
    if let Some(result) = body::draw_settlement::instruction(lowering, scope, instruction, next) {
        return (1, result);
    }
    if let Some(receipt) = scope.damage_sacrifice.take() {
        return (
            1,
            damage_sacrifice_shortfall(lowering, scope, instruction, receipt),
        );
    }
    if let Some(result) = payment::optional_untap(lowering, scope, instruction) {
        return (1, result);
    }
    if let Some(result) = color_payment(lowering, scope, instruction) {
        return (1, result);
    }
    if let Some(result) = payment::source_ante(lowering, scope, instruction) {
        return (1, result);
    }
    if let Some(result) = payment::tap_for_mana(lowering, scope, instruction) {
        return (1, result);
    }
    if let Some(result) = payment::step_host(lowering, scope, instruction) {
        return (1, result);
    }
    if let Some(result) = payment::target_mana_value(lowering, scope, instruction) {
        return (1, result);
    }
    if scope.in_repeated_choice {
        return (
            1,
            lowering.at(PathStep::Index(index), |lowering| {
                super::body::repeated_choice::flow(lowering, scope, instruction)
            }),
        );
    }
    if let Some(result) = attached::lower(lowering, scope, instructions, index) {
        return (1, result);
    }
    if let Some(result) = selected_counter_payment(lowering, scope, instruction) {
        return (1, result);
    }
    if let Some(result) = scope.counter_payment.take() {
        return (
            1,
            counter_payment_consumer(lowering, scope, instruction, result),
        );
    }
    if let ir::Instruction::Effect {
        result,
        operation: operation @ ir::Operation::BatchOptionalPayments { .. },
    } = instruction
    {
        if let Some(lowered) = lowering.at(PathStep::Index(index), |lowering| {
            lowering.field("operation", |lowering| {
                batch_payment(
                    lowering,
                    scope,
                    (operation, result),
                    instructions.get(index + 1),
                )
            })
        }) {
            return (2, lowered);
        }
        return (
            1,
            lowering.at(PathStep::Index(index), |lowering| {
                lowering.field("operation", |lowering| {
                    super::operation::batch_optional_payment(lowering, scope, operation, result)
                })
            }),
        );
    }
    if scope.batch_payment.is_some() {
        return (
            1,
            lowering.at(PathStep::Index(index), |lowering| {
                batch_payment_consumer(lowering, scope, instruction)
            }),
        );
    }
    // "You may copy it. If you do, you may cast the copy" is one offer, and
    // no payment of a cost.
    if let Some(lowered) =
        super::offered_copies::optional_copy(lowering, scope, &instructions[index..])
    {
        return match lowered {
            Ok(consumed) => (consumed, Ok(())),
            Err(refused) => (2, Err(refused)),
        };
    }
    if let ir::Instruction::Effect {
        result,
        operation:
            operation @ ir::Operation::PayCost {
                player,
                cost,
                optional,
            },
    } = instruction
        && let Some(ir::Instruction::If {
            condition,
            then,
            otherwise,
        }) = instructions.get(index + 1)
        && let either = super::either_paid::split(condition, result, then, otherwise)
        && let (condition, otherwise) = either
            .as_ref()
            .map_or((condition, otherwise), |(paid, refused)| (paid, refused))
        && let Some(negated) = tests_payment(condition, result)
    {
        let pair = Payment {
            receipt: result.0,
            player,
            cost,
            optional: *optional,
            negated,
            then,
            otherwise,
            last: index + 2 == instructions.len(),
        };
        if scope.extent == Extent::Whole
            && scope.resolution == Resolution::Spell
            && index == 1
            && instructions.len() == 3
            && matches!(
                &instructions[0],
                ir::Instruction::Effect {
                    operation: ir::Operation::Draw {
                        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                        amount: ir::Expr::Constant(1..),
                    },
                    ..
                }
            )
            && waterbend_discard(scope, &pair)
        {
            return (2, Ok(()));
        }
        if let Some(exile) = scope.exile_payment.as_mut() {
            if scope.extent == Extent::Whole
                && index == 1
                && index + 2 == instructions.len()
                && exile.pay(&pair).is_some()
            {
                return (2, Ok(()));
            }
            return (
                2,
                Err(lowering.refuse(
                    "Operation",
                    operation,
                    NodeCapability::Binding("exile payment"),
                )),
            );
        }
        if let Some(lowered) = total_sacrifice_payment::lower(lowering, scope, &pair) {
            return (2, lowered);
        }
        let sole = scope.extent == Extent::Whole
            && (instructions.len() == 2
                || (index == 0
                    && scope.life_loss_repeat == Some(super::bindings::LifeLossRepeat::Start)))
            && scope.emitter.body_is_empty();
        scope.amass_after_counter = amass_tail(scope, index, instructions, &pair);
        let sole = sole || scope.amass_after_counter;
        let lowered = lowering.at(PathStep::Index(index), |lowering| {
            lowering.field("operation", |lowering| {
                payment(
                    lowering,
                    scope,
                    operation,
                    &pair,
                    sole || counter_payment::ends_block(index, instructions, &pair),
                )
            })
        });
        return (2, lowered);
    }
    (
        1,
        lowering.at(PathStep::Index(index), |lowering| {
            lower_instruction(lowering, scope, instruction, instructions.len() == 1)
        }),
    )
}

fn color_payment(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    if let Some(result) = scope.color_choice_payment.take() {
        let ir::Instruction::If {
            condition,
            then,
            otherwise,
        } = instruction
        else {
            return Some(Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("color choice payment receipt"),
            )));
        };
        if !matches!(condition, ir::Condition::PaymentChosen(id) if id.0 == result)
            || !otherwise.instructions.is_empty()
            || then.instructions.len() != 1
            || !scope.final_step
        {
            return Some(Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("color choice payment receipt"),
            )));
        }
        scope.optional_resolution = true;
        let extent = std::mem::replace(&mut scope.extent, Extent::Whole);
        let lowered = body::lower_program(lowering, scope, then);
        scope.extent = extent;
        return Some(lowered);
    }
    if let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::PayCost {
                player: ir::PlayerRef::AbilityController,
                cost,
                optional: true,
            },
    } = instruction
        && scope.resolution == Resolution::Triggered
        && scope.extent == Extent::Whole
        && scope.emitter.body_is_empty()
        && !scope.bindings.announces()
        && scope.bindings.has_source()
        && !scope.optional_resolution
        && scope.payment.is_none()
        && let [
            ir::CostPart::PlayerAction {
                player: ir::PlayerRef::AbilityController,
                body: action,
            },
        ] = cost.parts.as_slice()
        && let [ir::Instruction::Effect { operation, .. }] = action.instructions.as_slice()
        && super::chosen::bind_payment_choice(scope, operation)
    {
        scope.color_choice_payment = Some(result.0);
        return Some(Ok(()));
    }
    None
}

/// Lower the tested branch on its own, then verify the executable operand
/// required by the selected-counter continuation.
fn counter_payment_consumer(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    result: u32,
) -> Lowered<()> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Slot("selected counter receipt"),
        )
    };
    let ir::Instruction::If {
        condition,
        then,
        otherwise,
    } = instruction
    else {
        return Err(invalid(lowering));
    };
    if !scope.final_step
        || !matches!(condition, ir::Condition::Not(inner) if matches!(inner.as_ref(), ir::Condition::PaymentChosen(id) if id.0 == result))
        || !otherwise.instructions.is_empty()
    {
        return Err(invalid(lowering));
    }
    let mut branch = Scope {
        resolution: Resolution::Triggered,
        event_player: super::bindings::EventPlayer::EntryActor,
        bindings: super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    body::lower_program(lowering, &mut branch, then)?;
    let executable = branch
        .emitter
        .finish(vizier_rules::ProgramKind::TriggerResolution);
    let [player] = executable.parameters.as_slice() else {
        return Err(invalid(lowering));
    };
    let [
        Operation::ConstInt {
            out: amount_register,
            value: amount @ 1..,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs,
        },
        Operation::Return,
    ] = executable.operations.as_slice()
    else {
        return Err(invalid(lowering));
    };
    if player.value_type != ValueType::Player
        || !matches!(branch.event_player, super::bindings::EventPlayer::Read(actor) if actor == *player)
        || inputs.as_slice() != [*player, *amount_register]
        || !executable.captures.is_empty()
        || branch.damage_source != super::bindings::DamageSource::Implicit
    {
        return Err(invalid(lowering));
    }
    let actor = scope.emitter.parameter(ValueType::Player);
    scope.emitter.parameter(ValueType::ObjectSet);
    scope.event_player = super::bindings::EventPlayer::Read(actor);
    scope.object_choice = Some(crate::compiler_land_counter_choice::resolution_object_choice());
    if !scope
        .emitter
        .emit_sole_program(vizier_content_magic::land_entry_counter_choice::program(
            *amount,
        ))
    {
        return Err(invalid(lowering));
    }
    Ok(())
}

/// Consume the receipt only in the continuation supported by the deployed
/// action. The consumer owns its condition and paid branch independently.
/// "Any player may [pay a cost]. If a player does, ...": each player of the
/// set gets the offer once, and the test comes after all offers. `None` is the
/// damage of a triggered ability, whose decision has an owner of its own, and
/// a payment without its test.
fn batch_payment(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (operation, result): (&ir::Operation, &ir::ResultId),
    consumer: Option<&ir::Instruction>,
) -> Option<Lowered<()>> {
    let ir::Operation::BatchOptionalPayments {
        players,
        opportunities: ir::Expr::Constant(1),
        binding,
        cost,
        declined: None,
    } = operation
    else {
        return None;
    };
    let Some(ir::Instruction::If {
        condition,
        then,
        otherwise,
    }) = consumer
    else {
        return None;
    };
    let negated = tests_payment(condition, result)?;
    if scope.resolution == Resolution::Triggered
        && matches!(
            cost.parts.as_slice(),
            [ir::CostPart::PlayerAction { .. } | ir::CostPart::Choice(_)]
        )
    {
        return None;
    }
    if scope.extent == Extent::Step {
        return Some(Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("a payment as one step of another owner's sequence"),
        )));
    }
    let pair = Payment {
        receipt: result.0,
        player: &ir::PlayerRef::Bound(binding.clone()),
        cost,
        optional: true,
        negated,
        then,
        otherwise,
        last: false,
    };
    Some(accepted_payment::lower_batch(
        lowering,
        scope,
        &pair,
        (players, binding),
    ))
}

fn batch_payment_consumer(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Lowered<()> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Slot("batch payment receipt"),
        )
    };
    let Some(payment) = scope.batch_payment.take() else {
        return Err(invalid(lowering));
    };
    let ir::Instruction::If {
        condition,
        then,
        otherwise,
    } = instruction
    else {
        return Err(invalid(lowering));
    };
    if !scope.final_step
        || !matches!(condition, ir::Condition::PaymentChosen(id) if id.0 == payment.result)
        || !otherwise.instructions.is_empty()
    {
        return Err(invalid(lowering));
    }
    let [ir::Instruction::Effect { operation, .. }] = then.instructions.as_slice() else {
        return Err(invalid(lowering));
    };
    let followup = super::operation::batch_payment_followup(operation);
    if !matches!(
        (payment.sacrifice, payment.opponents_only, followup),
        (
            None,
            true,
            Some(super::operation::BatchPaymentFollowup::SacrificeSource)
        ) | (
            Some(_),
            false,
            Some(super::operation::BatchPaymentFollowup::DestroySource)
        )
    ) {
        return Err(invalid(lowering));
    }
    if scope.source_object().is_none() {
        return Err(invalid(lowering));
    }
    let program = crate::compiler_trigger_cardpack_lowering::optional_sacrifice_or_damage_program(
        payment
            .sacrifice
            .map_or(crate::PermanentType::Creature, |(kind, _)| kind),
        payment.sacrifice.map_or(0, |(_, count)| count),
        payment.damage,
        Some((payment.opponents_only, payment.sacrifice.is_none())),
    );
    if !scope.emitter.emit_sole_program(program) {
        return Err(invalid(lowering));
    }
    Ok(())
}

/// `Some(negated)` when the condition tests the payment `result`.
pub(super) fn tests_payment(condition: &ir::Condition, result: &ir::ResultId) -> Option<bool> {
    if let ir::Condition::PaymentChosen(paid) = condition {
        return (paid.0 == result.0).then_some(false);
    }
    if let ir::Condition::Not(inner) = condition
        && let ir::Condition::PaymentChosen(paid) = inner.as_ref()
    {
        return (paid.0 == result.0).then_some(true);
    }
    None
}

#[path = "flow_observed_mana.rs"]
mod observed_mana;
use observed_mana::observed_snow_choice;

pub(super) fn lower_instruction(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    sole: bool,
) -> Lowered<()> {
    match instruction {
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        } => {
            if sole
                && let Some(result) =
                    super::tokens::chosen::guarded(lowering, scope, condition, then, otherwise)
            {
                return result;
            }
            if sole
                && let Some(result) = super::mana::mana_choice::conditional_amount(
                    lowering, scope, condition, then, otherwise,
                )
            {
                return result;
            }
            if observed_snow_choice(scope, condition, then, otherwise, sole) {
                return Ok(());
            }
            if scope.life_stakes.is_some() {
                return super::coin::stake_conditional(lowering, scope, condition, then, otherwise);
            }
            if scope.coin_process.is_some() {
                return super::coin::conditional(lowering, scope, condition, then, otherwise);
            }
            if (sole || matches!(lowering.meld, Some(super::meld::Stage::ControllerGained)))
                && let Some(result) =
                    super::meld::guarded(lowering, scope, condition, then, otherwise)
            {
                return result;
            }
            if scope.inspection == Some(inspection::Stage::Looked) {
                return inspection::guard(lowering, scope, condition, then, otherwise, sole);
            }
            super::event_successor::guarded(
                lowering,
                scope,
                condition,
                otherwise,
                |lowering, scope| lower_if(lowering, scope, condition, then, otherwise),
            )
        }
        ir::Instruction::Optional { decider, body } => {
            if scope.life_stakes.is_some() {
                return super::coin::stake_optional(lowering, scope, instruction, decider, body);
            }
            if scope.observed_reward_stage == Some(super::bindings::ObservedRewardStage::Optional) {
                if !sole || !scope.whole_step || !super::players::event_subject_controller(decider)
                {
                    return Err(lowering.refuse(
                        "Instruction",
                        instruction,
                        NodeCapability::Slot("observed mana chooser"),
                    ));
                }
                scope.observed_reward_stage = Some(super::bindings::ObservedRewardStage::Mana);
                return body::lower_program(lowering, scope, body);
            }
            if let Some(lowered) = super::operation::optional_attach(lowering, scope, decider, body)
            {
                return lowered;
            }
            if let Some(lowered) = super::retarget::optional(lowering, scope, decider, body)
                .or_else(|| super::outside::optional(lowering, scope, decider, body))
            {
                return lowered;
            }
            lower_optional(lowering, scope, instruction, decider, body, sole)
        }
        ir::Instruction::Effect { .. } | ir::Instruction::Group(..) => {
            body::lower_instruction(lowering, scope, std::slice::from_ref(instruction)).map(|_| ())
        }
        ir::Instruction::Repeatable(..)
        | ir::Instruction::ForEachPlayer { .. }
        | ir::Instruction::ChooseOne { .. }
        | ir::Instruction::RepeatableWithLimit { .. }
        | ir::Instruction::ForEachObject { .. }
        | ir::Instruction::ForEachPlayerInTurnOrder { .. }
        | ir::Instruction::ForEachPlayerInChosenOrder { .. } => {
            Err(lowering.refuse("Instruction", instruction, NodeCapability::Lowering))
        }
    }
}

/// Boolean negation exchanges the two destinations of the same test.
/// Lowering the test once also keeps its reads in the original frame. "It's
/// not your turn" asks for another active player, which is the negation of
/// one test on the controller (rule 102.1).
pub(super) fn polarity(mut condition: &ir::Condition) -> (&ir::Condition, bool) {
    static YOUR_TURN: ir::Condition =
        ir::Condition::PlayerIsActive(ir::PlayerRef::AbilityController);
    let mut inverted = false;
    while let ir::Condition::Not(inner) = condition {
        condition = inner;
        inverted = !inverted;
    }
    if another_player_is_active(condition) {
        return (&YOUR_TURN, !inverted);
    }
    (condition, inverted)
}

fn another_player_is_active(condition: &ir::Condition) -> bool {
    matches!(
        condition,
        ir::Condition::ExistsPlayer {
            players: ir::PlayerSet::OthersThan(ir::PlayerRef::AbilityController),
            binding,
            condition,
        } if matches!(
            condition.as_ref(),
            ir::Condition::PlayerIsActive(ir::PlayerRef::Bound(player)) if player.0 == binding.0
        )
    )
}

pub(super) fn conditional(
    condition: Register,
    inverted: bool,
    mut then_operations: Vec<Operation>,
    mut else_operations: Vec<Operation>,
) -> Operation {
    if inverted {
        std::mem::swap(&mut then_operations, &mut else_operations);
    }
    Operation::If {
        condition,
        then_operations,
        else_operations,
    }
}

/// "If <condition>, <then>. Otherwise, <otherwise>." The condition is read
/// when the instruction is performed (rule 608.2c) and each branch is
/// emitted as its own block. The engine resumes a decision in a branch only
/// where `choice_prefix` can rebuild it.
pub(super) fn lower_if(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Lowered<()> {
    if let Some(result) =
        super::condition_leaf::if_searched(lowering, scope, condition, then, otherwise)
    {
        return result;
    }
    if let Some(result) = super::guess::guard(lowering, scope, condition, then, otherwise) {
        return result;
    }
    if let Some(result) = recipient_riders::lower(lowering, scope, condition, then, otherwise) {
        return result;
    }
    if let Some(result) = life_difference::guard(lowering, scope, condition, then, otherwise) {
        return result;
    }
    if let Some(receipt) = scope.sacrifice_receipt.take() {
        return sacrifice_if(lowering, scope, condition, then, otherwise, receipt);
    }
    if source_subtype::guard(lowering, scope, condition, then, otherwise)? {
        return Ok(());
    }
    let (condition, inverted) = polarity(condition);
    if matches!(
        scope.attached_counter,
        Some(super::bindings::AttachedCounter::Placed)
    ) {
        let threshold = attached_counter_threshold(condition);
        if inverted
            || !scope.final_step
            || !otherwise.instructions.is_empty()
            || threshold.is_none()
        {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Binding("attached counter threshold"),
            ));
        }
        scope.attached_counter = threshold.map(super::bindings::AttachedCounter::Checked);
        let extent = scope.extent;
        scope.extent = Extent::Whole;
        let result = lowering.field("then", |lowering| {
            body::lower_program(lowering, scope, then)
        });
        scope.extent = extent;
        result?;
        if scope.attached_counter.is_some() || !scope.emitter.is_sole_program() {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Binding("attached counter sacrifice consumer"),
            ));
        }
        return Ok(());
    }
    if matches!(
        scope.attached_counter,
        Some(super::bindings::AttachedCounter::HostPlaced)
    ) {
        let ir::Condition::ObjectMatches {
            object,
            filter:
                ir::ObjectFilter::Counters {
                    comparison: ir::Comparison::GreaterOrEqual,
                    kind: Some(oracle_ir::counter::CounterKind::PowerToughness(1, 0)),
                    value: ir::Expr::Constant(value),
                },
        } = condition
        else {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Binding("attached counter guard"),
            ));
        };
        let threshold = u32::try_from(*value).ok().filter(|value| *value > 0);
        if inverted
            || !scope.final_step
            || !otherwise.instructions.is_empty()
            || !matches!(object, ir::ObjectRef::AttachedToCurrentOrLastKnown(source) if matches!(source.as_ref(), ir::ObjectRef::Source))
            || threshold.is_none()
        {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Binding("attached counter guard"),
            ));
        }
        scope.attached_counter = threshold.map(super::bindings::AttachedCounter::HostChecked);
        let extent = scope.extent;
        scope.extent = Extent::Whole;
        let result = lowering.field("then", |lowering| {
            body::lower_program(lowering, scope, then)
        });
        scope.extent = extent;
        result?;
        if scope.attached_counter.is_some() || !scope.emitter.is_sole_program() {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Binding("attached counter consumer"),
            ));
        }
        return Ok(());
    }
    if let Some(super::bindings::SourceCounterRemoval::Removed(removed)) =
        scope.source_counter_removal
    {
        let ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter:
                ir::ObjectFilter::Counters {
                    comparison: ir::Comparison::Equal,
                    kind: Some(kind),
                    value: ir::Expr::Constant(0),
                },
        } = condition
        else {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Binding("removed source counter guard"),
            ));
        };
        if inverted
            || !scope.final_step
            || !otherwise.instructions.is_empty()
            || super::vocabulary::counter_kind(lowering, kind)? != removed
        {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Binding("removed source counter guard"),
            ));
        }
        scope.source_counter_removal =
            Some(super::bindings::SourceCounterRemoval::Checked(removed));
        let extent = scope.extent;
        scope.extent = Extent::Whole;
        let result = lowering.field("then", |lowering| {
            body::lower_program(lowering, scope, then)
        });
        scope.extent = extent;
        result?;
        if scope.source_counter_removal.is_some() || !scope.emitter.is_sole_program() {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Binding("removed source counter consumer"),
            ));
        }
        return Ok(());
    }
    if let Some(threshold) = opponent_counter_threshold(condition) {
        if !inverted
            || scope.resolution != Resolution::Triggered
            || !scope.source_entry
            || !scope.final_step
            || !scope.emitter.body_is_empty()
            || scope.bindings.announces()
            || scope.controller_sacrifice.is_some()
            || !otherwise.instructions.is_empty()
        {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Engine("guard on a sacrifice that was not made"),
            ));
        }
        scope.sacrifice_unless = Some(threshold);
        let extent = scope.extent;
        scope.extent = Extent::Whole;
        let result = lowering.field("then", |lowering| {
            body::lower_program(lowering, scope, then)
        });
        scope.extent = extent;
        let consumed = scope.sacrifice_unless.take().is_none();
        result?;
        if !consumed || !scope.emitter.body_is_empty() || scope.controller_sacrifice.is_none() {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Binding("conditional sacrifice consumer"),
            ));
        }
        return Ok(());
    }
    if let Some(result) =
        super::object_test::host_branch(lowering, scope, condition, inverted, then, otherwise)
    {
        return result;
    }
    let outer = scope.sacrifice_share;
    let share = super::receipt::tested_share(scope, condition);
    scope.sacrifice_share = share;
    let tests = lowering.field("condition", |lowering| {
        branch_guard::lower(lowering, scope, condition)
    });
    let positive = scope.sacrifice_share.or(outer);
    let (then, otherwise) = super::event_successor::exclusive(
        lowering,
        scope,
        |lowering, scope| {
            scope.sacrifice_share = if inverted { outer } else { positive };
            branch(lowering, scope, "then", then)
        },
        |lowering, scope| {
            scope.sacrifice_share = if inverted { positive } else { outer };
            branch(lowering, scope, "otherwise", otherwise)
        },
    );
    scope.sacrifice_share = outer;
    let (tests, mut then_branch, mut else_branch) = (tests?, then?, otherwise?);
    if inverted {
        std::mem::swap(&mut then_branch, &mut else_branch);
    }
    for operation in branch_guard::branches(tests, then_branch, else_branch, &mut scope.emitter) {
        scope.emitter.push(operation);
    }
    Ok(())
}

/// The event subject is the exact attacker retained by the subscription.
fn attached_counter_threshold(condition: &ir::Condition) -> Option<u32> {
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::EventSubject,
        filter:
            ir::ObjectFilter::Counters {
                comparison: ir::Comparison::GreaterOrEqual,
                kind: Some(oracle_ir::counter::CounterKind::PowerToughness(1, 1)),
                value: ir::Expr::Constant(count),
            },
    } = condition
    else {
        return None;
    };
    u32::try_from(*count).ok().filter(|count| *count > 0)
}

/// The threshold belongs to one opponent and the bound player must be the
/// same player whose counters are read. The caller supplies the evaluation time.
pub(super) fn opponent_counter_threshold(
    condition: &ir::Condition,
) -> Option<vizier_content_magic::OpponentCounterThreshold> {
    use oracle_ir::counter::{CounterKind, CounterName};
    let ir::Condition::ExistsPlayer {
        players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
        binding,
        condition,
    } = condition
    else {
        return None;
    };
    let ir::Condition::Compare {
        left:
            ir::Expr::CountCounters {
                recipients,
                kind: Some(CounterKind::Named(CounterName::PoisonCounter)),
                information: ir::Information::CurrentOrLastKnown,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(count),
            },
    } = condition.as_ref()
    else {
        return None;
    };
    if !matches!(recipients.as_ref(), ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::Bound(player))) if player.0 == binding.0)
    {
        return None;
    }
    let count = u32::try_from(*count).ok().filter(|count| *count > 0)?;
    Some(vizier_content_magic::OpponentCounterThreshold {
        counter: crate::CounterKind::Poison,
        count,
    })
}

/// One branch's operations. The branch lowers into a nested block of the
/// emitter, so its reads run only when the branch does.
pub(super) fn branch(
    lowering: &mut Lowering,
    scope: &mut Scope,
    name: &'static str,
    program: &ir::Program,
) -> Lowered<Vec<Operation>> {
    scope.emitter.open_block();
    scope.branch_blocks += 1;
    // What the branch moved or chose is not defined after it.
    let noted: (BTreeSet<u32>, BTreeSet<u32>) = (
        scope.batch_moves.keys().copied().gather(),
        scope.card_selections.keys().copied().gather(),
    );
    let placed = scope.placed_choices;
    let chosen = (
        scope.chosen_color,
        scope.chosen_subtype,
        scope.chosen_basic_land,
        scope.chosen_card_type,
        scope.chosen_number,
        scope.listed_keywords.clone(),
        scope.chosen_parity,
    );
    let lowered = lowering.field(name, |lowering| {
        body::lower_program(lowering, scope, program)
    });
    let operations = scope.emitter.close_block();
    scope.branch_blocks -= 1;
    scope
        .batch_moves
        .retain(|result, _| noted.0.contains(result));
    scope
        .card_selections
        .retain(|result, _| noted.1.contains(result));
    // An answer that a block asks for is not defined after it.
    if scope.placed_choices != placed {
        (
            scope.chosen_color,
            scope.chosen_subtype,
            scope.chosen_basic_land,
            scope.chosen_card_type,
            scope.chosen_number,
            scope.listed_keywords,
            scope.chosen_parity,
        ) = chosen;
    }
    lowered?;
    if let Some(slot) = branch_gap(&operations, true) {
        return Err(lowering.field(name, |lowering| {
            lowering.refuse("Program", program, NodeCapability::Engine(slot))
        }));
    }
    if operations.iter().any(|operation| {
        matches!(operation, Operation::ApplyAction { kind, .. }
            if vizier_rules::choice_prefix::stages(*kind))
    }) {
        scope.branch_decision = true;
    }
    Ok(operations)
}

/// The engine capability a branch lacks, if its operations need one.
pub(super) fn unsupported_in_branch(operations: &[Operation]) -> Option<&'static str> {
    branch_gap(operations, false)
}

/// The same check for a branch of "if <condition>". There `discards` admits a
/// random discard: the frame checks the order of the whole program
/// (`choice_prefix::random_discard_follows_change`).
fn branch_gap(operations: &[Operation], discards: bool) -> Option<&'static str> {
    for operation in operations {
        if let Operation::ApplyAction { kind, inputs, .. } = operation {
            // These decisions have conditional cursor contracts. The
            // completed program must pass them at the frame boundary.
            // A counter payment is a typed continuation of its one effect,
            // in a branch or not.
            // The new targets of a copy or of a stack object are a
            // continuation of that one effect too. The frame refuses any
            // effect beside them.
            if !vizier_rules::choice_prefix::stages(*kind)
                && *kind != ActionKind::CounterTargetUnlessControllerPays
                && *kind != ActionKind::CopyStackObject
                && *kind != ActionKind::CopyStackObjectForEach
                && *kind != ActionKind::RetargetStackObject
                && !matches!(
                    kind.invocation_suspension(inputs.len()),
                    ActionSuspension::Never
                )
            {
                return Some("decision within a sequence");
            }
            if *kind == ActionKind::DiscardRandom && !discards {
                return Some("random discard in a branch");
            }
        }
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
            && let Some(slot) = branch_gap(then_operations, discards)
                .or_else(|| branch_gap(else_operations, discards))
        {
            return Some(slot);
        }
    }
    None
}

/// The register of a condition's truth at this instruction.
/// The occurrence is the union of taking control and entering under control.
/// Both alternatives are needed for the engine's acquisition history query.
fn source_acquired_history(condition: &ir::Condition) -> bool {
    let ir::Condition::Compare {
        left:
            ir::Expr::EventHistory {
                event,
                window: ir::HistoryWindow::ThisTurn,
                measure: ir::HistoryMeasure::Occurrences,
            },
        test: ir::NumberTest::Compare { comparison, value },
    } = condition
    else {
        return false;
    };
    if !matches!(
        (comparison, value),
        (ir::Comparison::Greater, ir::Expr::Constant(0))
            | (ir::Comparison::GreaterOrEqual, ir::Expr::Constant(1))
    ) {
        return false;
    }
    let ir::EventSpec::AnyOf(events) = event.as_ref() else {
        return false;
    };
    let [first, second] = events.as_slice() else {
        return false;
    };
    let control = |event: &ir::EventSpec| {
        matches!(
            event,
            ir::EventSpec::ControlChanges {
                objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
                from: ir::PlayerSet::All,
                to: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            }
        )
    };
    let entry = |event: &ir::EventSpec| {
        let ir::EventSpec::Player {
            event: ir::PlayerEvent::EntersUnderControl,
            players: ir::PlayerSet::All,
            objects: Some(ir::ObjectFilter::AllOf(filters)),
        } = event
        else {
            return false;
        };
        filters.len() == 2
            && filters
                .iter()
                .any(|f| matches!(f, ir::ObjectFilter::SameObject(ir::ObjectRef::Source)))
            && filters.iter().any(|f| {
                matches!(
                    f,
                    ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                        ir::PlayerRef::AbilityController
                    ))
                )
            })
    };
    control(first) && entry(second) || control(second) && entry(first)
}

/// "If a nonland permanent left the battlefield or a spell was warped".
fn void_test(scope: &mut Scope, condition: &ir::Condition) -> Option<Register> {
    if !super::turn_history::void_history(condition) {
        return None;
    }
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::VoidCondition,
        inputs: Vec::new(),
    });
    Some(out)
}

/// Whether this source is suspected. Resolution validates the source
/// incarnation before it reads its state, and the deployed cursor can evaluate
/// this live query at program entry.
fn suspected_source(scope: &mut Scope, condition: &ir::Condition) -> Option<Register> {
    if !matches!(
        condition,
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::State(ir::ObjectState::Suspected),
        }
    ) || !scope.emitter.body_is_empty()
    {
        return None;
    }
    let target = scope
        .source()
        .filter(|target| target.value_type == ValueType::Target)?;
    let object = scope.emitter.register(ValueType::Object);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: object,
        kind: QueryKind::TargetObject,
        inputs: vec![target],
    });
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::ObjectIsSuspected,
        inputs: vec![object],
    });
    Some(out)
}

pub(super) fn lower_condition(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Lowered<Register> {
    super::branch_guard::refuse_declined(lowering, scope, condition)?;
    lower_admitted(lowering, scope, condition)
}

fn lower_admitted(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Lowered<Register> {
    // Before the reading of the source as a candidate, which would split the
    // two halves of what the card keeps.
    if let Some(out) = super::held_as_cast::read(lowering, scope, condition) {
        return Ok(out);
    }
    if let Some(equivalent) = condition_leaf::arrived_in(condition) {
        return lower_condition(lowering, scope, &equivalent);
    }
    if let Some(counted) = super::receipt_value::tested_receipt(lowering, condition) {
        return lower_condition(lowering, scope, &counted);
    }
    if let ir::Condition::ObjectMatches { object, filter } = condition
        && let Some(about) = super::candidate_about::condition(filter, object)
    {
        return lowering.field("filter", |lowering| {
            lower_condition(lowering, scope, &about)
        });
    }
    if let Some(value) = super::participation::condition(lowering, scope, condition) {
        return value;
    }
    if let Some(value) = super::event_subject::exploited_subject(scope, condition) {
        return Ok(value);
    }
    if let Some(out) = super::object_test::after_placement(lowering, scope, condition)? {
        return Ok(out);
    }
    if let Some(suspected) = suspected_source(scope, condition) {
        return Ok(suspected);
    }
    if source_acquired_history(condition)
        && scope.source_event
        && scope.resolution == Resolution::Triggered
        && scope.emitter.body_is_empty()
        && let Some(source) = scope.source_object()
    {
        let controller = scope.controller();
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::ObjectAcquiredByThisTurn,
            inputs: vec![source, controller],
        });
        scope.source_acquisition_history = true;
        return Ok(out);
    }
    // The deployed resolution cursor recognizes this live read only as the
    // first operation of an untargeted spell. Earlier effects need a cursor
    // that commits them before the designation is queried.
    if let ir::Condition::PlayerState {
        player: ir::PlayerRef::AbilityController,
        state: ir::PlayerState::CitysBlessing,
    } = condition
        && scope.spell_entry()
    {
        let player = scope.controller();
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::PlayerHasCitysBlessing,
            inputs: vec![player],
        });
        return Ok(out);
    }
    if let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter,
    } = condition
        && super::turn_history::blocked_since_upkeep(filter)
        && let Some(source) = scope.source()
    {
        let controller = scope.controller();
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::ObjectBlockedOrWasBlockedSinceLastUpkeep,
            inputs: vec![source, controller],
        });
        return Ok(out);
    }
    // A damage recipient can also be a player. Test the recipient
    // directly so that the non-object alternative selects the other arm.
    if let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::RecipientObject { slot, index },
        filter: ir::ObjectFilter::AllOf(filters),
    } = condition
        && scope.emitter.body_is_empty()
        && let Some(binding) = scope.bindings.target(slot.0, *index)
        && binding.register.value_type == ValueType::Target
        && let [
            ir::ObjectFilter::CardType(kind),
            ir::ObjectFilter::Color(color),
        ]
        | [
            ir::ObjectFilter::Color(color),
            ir::ObjectFilter::CardType(kind),
        ] = filters.as_slice()
        && let Some(kind) = super::vocabulary::permanent_type(kind)
        && let Some(color) = super::vocabulary::fixed_color(color)
    {
        let types = scope.emitter.constant(i64::from(kind.runtime_bit()));
        let colors = scope.emitter.constant(i64::from(color.runtime_bit()));
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::TargetMatchesCharacteristics,
            inputs: vec![binding.register, types, colors],
        });
        return Ok(out);
    }
    if let Some(value) = void_test(scope, condition) {
        return Ok(value);
    }
    if let ir::Condition::Outcome(ir::PriorOutcome::NoVotes) = condition
        && let Some(value) = super::voting::no_votes(scope)
    {
        return Ok(value);
    }
    if let ir::Condition::MostVotes { option, tied } = condition {
        return super::voting::tally(lowering, scope, option, Some(*tied));
    }
    if let ir::Condition::PlayerIsActive(player) = condition {
        return lowering.field("PlayerIsActive", |lowering| {
            super::players::is_active(lowering, scope, player)
        });
    }
    // The game has no teams, so a player's team is that player alone
    // (rules 102.1 and 810).
    if let ir::Condition::SameTeam { player, other } = condition {
        return lowering.field("SameTeam", |lowering| {
            super::players::is_same(lowering, scope, player, other)
        });
    }
    if let ir::Condition::ObjectMatches {
        object: object @ ir::ObjectRef::Target { .. },
        filter,
    } = condition
        && scope.bindings.single_permanent_target()
        && scope.emitter.body_is_empty()
    {
        return target_matches(lowering, scope, object, filter);
    }
    if let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Target { slot, index },
        filter: ir::ObjectFilter::Color(color),
    } = condition
        && scope.emitter.body_is_empty()
        && let Some(target) = scope.bindings.target(slot.0, *index)
        && target.register.value_type == ValueType::Target
        && let Some(color) = super::vocabulary::fixed_color(color)
    {
        let mask = scope.emitter.constant(i64::from(color.runtime_bit()));
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::TargetHasColors,
            inputs: vec![target.register, mask],
        });
        return Ok(out);
    }
    if scope.resolution == Resolution::Spell
        && matches!(
            condition,
            ir::Condition::ObjectMatches {
                object: ir::ObjectRef::Source,
                filter: ir::ObjectFilter::State(ir::ObjectState::CostPaid(ir::CastCost::Prowl))
            }
        )
    {
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::SpellProwlPaid,
            inputs: vec![],
        });
        return Ok(out);
    }
    if let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter:
            ir::ObjectFilter::Property {
                property: ir::Property::Power,
                test,
            },
    } = condition
        && scope.resolution == Resolution::Triggered
    {
        let left = ir::Expr::ObjectProperty {
            object: ir::ObjectRef::Source,
            property: ir::Property::Power,
            information: ir::Information::CurrentOrLastKnown,
        };
        return lower_comparison(lowering, scope, &left, test);
    }
    if let Some(out) = cast_in_own_main_phase(scope, condition) {
        return Ok(out);
    }
    let optional = lowering.optional_cost();
    if let Some(out) = super::cast_facts::spell_condition(scope, condition, optional) {
        return Ok(out);
    }
    if let ir::Condition::PlayerState { player, state } = condition
        && let Some(holds) = super::player_facts::state(lowering, scope, player, *state)
    {
        return holds;
    }
    if let Some(holds) = super::object_test::source_zone(lowering, scope, condition) {
        return holds;
    }
    if let Some(matches) = super::filtered_history::own_cast_of_the_game(lowering, scope, condition)
        .or_else(|| super::object_condition::lower(lowering, scope, condition))
        .or_else(|| super::object_test::paid_object(lowering, scope, condition))
    {
        return matches;
    }
    if let Some(holds) = super::object_test::zone_top(lowering, scope, condition) {
        return holds;
    }
    if let Some(holds) = super::players::named_member(lowering, scope, condition) {
        return holds;
    }
    if let Some(holds) = super::player_extreme::exists(lowering, scope, condition) {
        return holds;
    }
    if let Some(holds) = condition_leaf::read(lowering, scope, condition) {
        return holds;
    }
    if let Some(equivalent) = condition_leaf::normalized(condition) {
        return lower_condition(lowering, scope, &equivalent);
    }
    if let Some(holds) = super::recorded_moves::arrival_test(lowering, scope, condition) {
        return holds;
    }
    let ir::Condition::Compare { left, test } = condition else {
        return Err(lowering.refuse("Condition", condition, condition_leaf::gap(condition)));
    };
    lower_comparison(lowering, scope, left, test)
}

/// Addendum is an ability word (CR 207.2c). The printed condition reads this
/// spell's actual cast, including who cast it. A copy or another resolution
/// frame cannot borrow the current turn's timing.
fn cast_in_own_main_phase(scope: &mut Scope, condition: &ir::Condition) -> Option<Register> {
    if scope.resolution != Resolution::Spell
        || !matches!(
            condition,
            ir::Condition::ObjectMatches {
                object: ir::ObjectRef::Source,
                filter: ir::ObjectFilter::State(ir::ObjectState::CastDuringOwnMainPhase),
            }
        )
    {
        return None;
    }
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::SpellCastDuringOwnMainPhase,
        inputs: Vec::new(),
    });
    Some(out)
}

fn lower_comparison(
    lowering: &mut Lowering,
    scope: &mut Scope,
    left: &ir::Expr,
    test: &ir::NumberTest,
) -> Lowered<Register> {
    let ir::NumberTest::Compare { comparison, value } = test else {
        return Err(lowering.field("test", |lowering| {
            lowering.refuse("NumberTest", test, NodeCapability::Lowering)
        }));
    };
    // Turn flags record whether the event occurred, never the number
    // of occurrences or the total amount. Only use them for "at least one".
    if matches!(comparison, ir::Comparison::GreaterOrEqual)
        && matches!(value, ir::Expr::Constant(1))
        && let Some((kind, player)) = turn_flag(left)
    {
        let input = lowering.field("left", |lowering| {
            super::players::lower_player(lowering, scope, player)
        })?;
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out,
            kind,
            inputs: vec![input],
        });
        return Ok(out);
    }
    // A count is nonnegative, so twice its floor half equals it exactly
    // when it is even. The test's constant selects the required parity.
    if let (
        ir::Comparison::SameParity | ir::Comparison::DifferentParity,
        ir::Expr::Constant(parity @ (0 | 1)),
    ) = (comparison, value)
        && matches!(left, ir::Expr::CountObjects(_))
    {
        let count = lowering.field("left", |lowering| values::lower_int(lowering, scope, left))?;
        let two = scope.emitter.constant(2);
        let half = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedDivide {
            out: half,
            dividend: count,
            divisor: two,
            rounding: vizier_rules::IntegerDivisionRounding::Floor,
        });
        let doubled = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedMultiply {
            out: doubled,
            left: half,
            right: two,
        });
        let out = scope.emitter.register(ValueType::Bool);
        let even = matches!(comparison, ir::Comparison::SameParity) == (*parity == 0);
        scope.emitter.push(Operation::CompareInt {
            out,
            left: doubled,
            right: count,
            comparison: if even {
                IntegerComparison::Equal
            } else {
                IntegerComparison::NotEqual
            },
        });
        return Ok(out);
    }
    let comparison = match comparison {
        ir::Comparison::Equal => Some(IntegerComparison::Equal),
        ir::Comparison::NotEqual => Some(IntegerComparison::NotEqual),
        ir::Comparison::Less => Some(IntegerComparison::LessThan),
        ir::Comparison::LessOrEqual => Some(IntegerComparison::LessThanOrEqual),
        ir::Comparison::Greater => Some(IntegerComparison::GreaterThan),
        ir::Comparison::GreaterOrEqual => Some(IntegerComparison::GreaterThanOrEqual),
        ir::Comparison::SameParity | ir::Comparison::DifferentParity => None,
    };
    let left = lowering.field("left", |lowering| values::lower_int(lowering, scope, left));
    let right = lowering.field("test", |lowering| {
        lowering.field("value", |lowering| {
            values::lower_int(lowering, scope, value)
        })
    });
    let Some(comparison) = comparison else {
        return Err(lowering.field("test", |lowering| {
            lowering.refuse(
                "NumberTest",
                test,
                NodeCapability::Engine("odd or even of a chosen or computed number"),
            )
        }));
    };
    let (left, right) = (left?, right?);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        left,
        right,
        comparison,
    });
    Ok(out)
}

/// The sole announced permanent passed resolution validation (608.2b).
/// Before the first body effect it is still the same incarnation. A later
/// test can require last known information and must bind its own read.
fn target_matches(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
    filter: &ir::ObjectFilter,
) -> Lowered<Register> {
    // A computed bound belongs to the resolving instruction, never
    // the announced target predicate. Use the ordinary expression owners
    // for both operands, leaving fixed predicates to the filter owner.
    if let ir::ObjectFilter::Property { property, test } = filter
        && let ir::NumberTest::Compare { value, .. } = test
        && !matches!(value, ir::Expr::Constant(_))
    {
        let left = ir::Expr::ObjectProperty {
            object: object.clone(),
            property: property.clone(),
            information: ir::Information::CurrentOrLastKnown,
        };
        return lowering.field("filter", |lowering| {
            lower_comparison(lowering, scope, &left, test)
        });
    }
    let target = lowering.field("object", |lowering| {
        objects::lower_object(lowering, scope, object)
    })?;
    let selection = lowering.field("filter", |lowering| {
        super::filter::lower_performed(lowering, scope, filter)
    })?;
    let out = scope.emitter.register(ValueType::Bool);
    let Some(predicate) = selection.predicate else {
        scope
            .emitter
            .push(Operation::ConstBool { out, value: true });
        return Ok(out);
    };
    let inputs = super::filter::registers(lowering, scope, selection.inputs)?;
    let bound = scope.emitter.register(ValueType::Object);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: bound,
        kind: QueryKind::TargetObject,
        inputs: vec![target],
    });
    push_object_test(scope, out, bound, predicate, inputs);
    Ok(out)
}

/// Whether one object satisfies the shared predicate.
pub(super) fn object_matches(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: Register,
    predicate: vizier_rules::ObjectPredicate,
    inputs: Vec<super::filter::Input>,
) -> Lowered<Register> {
    let inputs = super::filter::registers(lowering, scope, inputs)?;
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    push_object_test(scope, out, object, predicate, inputs);
    Ok(out)
}

pub(super) fn push_object_test(
    scope: &mut Scope,
    out: Register,
    bound: Register,
    predicate: vizier_rules::ObjectPredicate,
    inputs: Vec<Register>,
) {
    let singleton = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::AsObjectSet {
        out: singleton,
        input: bound,
    });
    let matched = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::SelectMatching {
        out: matched,
        objects: singleton,
        predicate,
        inputs,
        maximum: 1,
    });
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::ObjectInSet,
        inputs: vec![bound, matched],
    });
}

fn turn_flag(expr: &ir::Expr) -> Option<(QueryKind, &ir::PlayerRef)> {
    let ir::Expr::EventHistory {
        event,
        window: ir::HistoryWindow::ThisTurn,
        measure: ir::HistoryMeasure::Occurrences,
    } = expr
    else {
        return None;
    };
    if let ir::EventSpec::Player {
        event,
        players: ir::PlayerSet::One(player),
        objects: None,
    } = event.as_ref()
    {
        if matches!(event, ir::PlayerEvent::GainsLife) {
            return Some((QueryKind::PlayerGainedLifeThisTurn, player));
        }
        if matches!(event, ir::PlayerEvent::Attacks) {
            return Some((QueryKind::PlayerAttackedThisTurn, player));
        }
    }
    if let ir::EventSpec::Object {
        event: ir::ObjectEvent::LeavesBattlefield,
        objects: ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(player)),
    } = event.as_ref()
    {
        return Some((QueryKind::PlayerPermanentLeftBattlefieldThisTurn, player));
    }
    None
}

/// A trigger can put one optional decision around its whole resolution
/// (rule 603.5). An optional draw, life gain or search retains its own
/// decision and resumption contract.
fn lower_optional(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    decider: &ir::PlayerRef,
    body: &ir::Program,
    sole: bool,
) -> Lowered<()> {
    // When the same player may move any number from a permanent, the
    // all-zero allocation already declines. No choice or payment precedes
    // this standalone division and no later instruction observes its result.
    if sole
        && scope.extent == Extent::Whole
        && matches!(decider, ir::PlayerRef::AbilityController)
        && matches!(
            body.instructions.as_slice(),
            [ir::Instruction::Effect {
                operation: ir::Operation::MoveCounters {
                    actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    from: ir::ObjectSet::One(_),
                    to: ir::ObjectSet::Zone {
                        kind: ir::ObjectKind::Permanent,
                        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                        ..
                    },
                    kind: Some(_),
                    amount: ir::MovedCounters::AnyNumber,
                },
                ..
            }]
        )
    {
        return lowering.field("body", |lowering| {
            body::lower_program(lowering, scope, body)
        });
    }
    if super::aura_combat::applies(scope) {
        if !sole
            || !matches!(decider, ir::PlayerRef::AbilityController)
            || scope.aura_combat_optional
        {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Slot("combat attachment choice"),
            ));
        }
        scope.aura_combat_optional = true;
        return lowering.field("body", |lowering| {
            body::lower_program(lowering, scope, body)
        });
    }
    if super::combat_objects::optional_block(scope, decider, body) {
        return Ok(());
    }
    if matches!(
        scope.reattachment,
        Some(super::reattach::Reattachment::Destroyed)
    ) && scope.final_step
        && super::reattach::controller(decider)
    {
        return super::reattach::optional(lowering, scope, instruction, body);
    }
    let defender = matches!(decider, ir::PlayerRef::DefendingPlayerOf(object)
        if matches!(object.as_ref(), ir::ObjectRef::Source))
        && matches!(
            scope.event_player,
            super::bindings::EventPlayer::Defender(_)
        );
    // "Target player may search their library": the engine asks the player
    // who makes the search (rule 603.5).
    let searcher_decides = super::search::searcher_decides(decider, body);
    // "That player may cast it": the offer asks its player, so it needs no
    // separate question whoever that player is.
    if super::play_cards::is_one_cast(body)
        && let Some(cast) = super::play_cards::lower_optional(lowering, scope, decider, body)
    {
        cast?;
        if sole
            && scope.extent == Extent::Whole
            && scope.inspection == Some(inspection::Stage::Looked)
            && super::play_cards::offers_inspected_top(body)
        {
            scope.inspection = Some(inspection::Stage::Offered);
        }
        return Ok(());
    }
    if !matches!(decider, ir::PlayerRef::AbilityController) && !defender && !searcher_decides {
        return offered(lowering, scope, decider, body);
    }
    if sole
        && scope.extent == Extent::Whole
        && !defender
        && let Some(payment) = super::frame::payment_reflexive::lower(lowering, scope, body)
    {
        return payment;
    }
    // An offered X is one payment where it stands, so other instructions can
    // stand around it, also in the branch of a condition.
    let whole = sole && scope.extent == Extent::Whole;
    if !defender
        && let Some(offered) = super::reflexive::offered_payment(body)
            .filter(|rewritten| {
                // Inside a conditional, a fixed mana payment is itself
                // optional. Ask once, in the branch, and let its receipt
                // control creation of the reflexive trigger (rule 603.12).
                whole
                    || scope.extent != Extent::Step
                        && (super::offered_x::is_offered(rewritten)
                            || matches!(rewritten.first(), Some(ir::Instruction::Effect {
                                operation: ir::Operation::PayCost { cost, .. }, ..
                            }) if matches!(cost.parts.as_slice(), [ir::CostPart::Mana(_)])))
            })
            .or_else(|| {
                whole
                    .then(|| super::reflexive::offered_action(body))
                    .flatten()
            })
    {
        return lower_at(lowering, scope, &offered, 0).1;
    }
    if let Some(cast) = super::play_cards::lower_optional(lowering, scope, decider, body) {
        return cast;
    }
    if let Some(result) = optional::staged_tap_state(lowering, scope, decider, body, sole) {
        return result;
    }
    // A keyword with a built-in decline can start a spell. The frame
    // checks that the combined IR has a supported continuation before
    // accepting the following instruction.
    if scope.extent == Extent::Whole
        && (sole || (scope.resolution == Resolution::Spell && scope.emitter.body_is_empty()))
        && let [
            ir::Instruction::Effect {
                operation: operation @ ir::Operation::Keyword { actor, action },
                ..
            },
        ] = body.instructions.as_slice()
        && let Some(result) =
            super::keyword_action::lower_optional_keyword(lowering, scope, operation, actor, action)
    {
        return result;
    }
    if scope.sacrifice_share.is_some()
        && let Some(choice) = super::operation::optional_move(lowering, scope, decider, body)
    {
        return choice;
    }
    if !sole
        || scope.extent != Extent::Whole
        || (!defender && scope.resolution != Resolution::Triggered)
    {
        return offered(lowering, scope, decider, body);
    }
    // A defending player can make this decision only when the event frame
    // captured that player, and the effect must use the same player.
    if defender {
        let [
            ir::Instruction::Effect {
                operation:
                    ir::Operation::Draw {
                        players: ir::PlayerSet::One(player),
                        amount: ir::Expr::Constant(amount),
                    },
                ..
            },
        ] = body.instructions.as_slice()
        else {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine("optional resolution"),
            ));
        };
        if !matches!(player, ir::PlayerRef::DefendingPlayerOf(object) if matches!(object.as_ref(), ir::ObjectRef::Source))
            || !(1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(amount)
        {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Slot("optional player and amount"),
            ));
        }
        if scope.resolution != Resolution::Triggered {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine("optional resolution"),
            ));
        }
        let player = super::players::lower_player(lowering, scope, decider)?;
        let amount_register = scope.emitter.constant(*amount);
        scope.emitter.require(Capability::PlayerDecision);
        super::operation::apply(
            scope,
            ActionKind::MayDrawCards,
            vec![player, amount_register],
            u16::try_from(*amount).unwrap_or(u16::MAX),
        );
        return Ok(());
    }
    if let [
        ir::Instruction::Effect {
            operation: ir::Operation::Search { .. },
            ..
        },
        ..,
    ] = body.instructions.as_slice()
    {
        return super::search::lower_optional(lowering, scope, instruction, body);
    }
    if super::card_choice::asked_by(body) || accepted_payment::planeswalks(body) {
        return offered(lowering, scope, decider, body);
    }
    optional::trigger(lowering, scope, instruction, body)
}

/// Ask the player, then do the body if the answer is yes (rule 608.2d). The
/// frame checks that the engine can pause at this place in the program.
pub(super) fn offered(
    lowering: &mut Lowering,
    scope: &mut Scope,
    decider: &ir::PlayerRef,
    body: &ir::Program,
) -> Lowered<()> {
    let player = lowering.field("decider", |lowering| {
        super::players::lower_player(lowering, scope, decider)
    })?;
    let seen = match accepted_payment::planeswalk_offer_test(scope, player, body) {
        Some(can) => Some(can),
        None => accepted_payment::top_card_offer_test(lowering, scope, player, decider, body)?,
    };
    let offer = |lowering: &mut Lowering, scope: &mut Scope| {
        let accepted = accepted_payment::ask(scope, player);
        let moved: Vec<u32> = scope.moved_targets.keys().copied().collect();
        let operations = branch(lowering, scope, "body", body)?;
        for result in scope.moved_targets.keys() {
            if !moved.contains(result) {
                scope.declinable_moves.insert(*result, accepted);
            }
        }
        scope
            .emitter
            .push(conditional(accepted, false, operations, Vec::new()));
        Ok(())
    };
    let Some(seen) = seen else {
        return offer(lowering, scope);
    };
    accepted_payment::branch_on(lowering, scope, seen, offer, |_, _| Ok(()))
}

/// The name-group action awards the win to the ability controller.
pub(super) fn controller_wins_game(operation: &ir::Operation) -> bool {
    matches!(
        operation,
        ir::Operation::Keyword {
            actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            action: ir::KeywordAction::WinGame,
        }
    )
}

fn artifact_copy_condition(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Lowered<()> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("attached copy name-group consumer"),
        )
    };
    let ir::Instruction::If {
        condition,
        then,
        otherwise,
    } = instruction
    else {
        return Err(invalid(lowering));
    };
    let ir::Condition::Compare {
        left,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(minimum),
            },
    } = condition
    else {
        return Err(invalid(lowering));
    };
    let [ir::Instruction::Effect { operation, .. }] = then.instructions.as_slice() else {
        return Err(invalid(lowering));
    };
    let minimum = u32::try_from(*minimum)
        .ok()
        .filter(|n| (1..=u32::from(MAXIMUM_BOUNDED_ITEMS)).contains(n));
    if !scope.final_step
        || !otherwise.instructions.is_empty()
        || !values::controlled_artifact_name_group(left)
        || !controller_wins_game(operation)
    {
        return Err(invalid(lowering));
    }
    let Some(minimum) = minimum else {
        return Err(invalid(lowering));
    };
    if !scope.emitter.install_unbound_sole_program(
        vizier_content_magic::artifact_name_group_program::program(minimum),
    ) {
        return Err(invalid(lowering));
    }
    Ok(())
}

/// A payment and the instruction that tests whether it was made.
pub(super) struct Payment<'a> {
    pub(super) receipt: u32,
    pub(super) player: &'a ir::PlayerRef,
    pub(super) cost: &'a ir::Cost,
    pub(super) optional: bool,
    /// The test is "unless": the branch runs when the payment was not made.
    pub(super) negated: bool,
    pub(super) then: &'a ir::Program,
    pub(super) otherwise: &'a ir::Program,
    /// No instruction of this program follows the payment and its test.
    pub(super) last: bool,
}

#[path = "total_sacrifice_payment.rs"]
mod total_sacrifice_payment;

#[path = "flow_stage_costs.rs"]
mod stage_costs;
#[path = "waterbend.rs"]
mod waterbend;
use waterbend::waterbend_discard;
pub(super) use waterbend::waterbend_staged;

/// A payment and its test share one decision. Use the dedicated discard
/// and draw sequence first. A triggered payment can instead bind its cost
/// to the frame and emit the consequence as a separate program.
fn payment(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
    sole: bool,
) -> Lowered<()> {
    if let Some(result) = payment_distributed_counters::lower(lowering, scope, pair, sole) {
        return result;
    }
    if sole
        && !lowering.payment_in_program
        && let Some(result) = accepted_payment::evidence(lowering, scope, operation, pair)
    {
        return result;
    }
    // Other payments whose consequence names the paid objects must
    // record them in the program itself.
    if (accepted_payment::guarded_top_mana(pair)
        || super::paid::uses_receipt(accepted_payment::outcomes(pair).0, pair.receipt))
        && let Some(result) = accepted_payment::lower(lowering, scope, pair)
    {
        return result;
    }
    if let Some(result) = super::paid_amount::offered(lowering, scope, operation, pair) {
        return result;
    }
    if let Some(result) = super::life_payment::offered(lowering, scope, operation, pair, sole) {
        return result;
    }
    if let Some(result) = super::offered_x::lower(lowering, scope, operation, pair, sole) {
        return result;
    }
    if sole && let Some(outcome) = ante_payment::lower(lowering, scope, pair) {
        return outcome;
    }
    if sole && let Some(result) = payment::continuous_branches(lowering, scope, operation, pair) {
        return result;
    }
    if sole && ownership::lower(scope, pair) {
        return Ok(());
    }
    if sole
        && scope.resolution == Resolution::Triggered
        && scope.payment.is_none()
        && scope.number_choice.is_none()
        && !scope.bindings.announces()
        && scope.emitter.body_is_empty()
        && pair.optional
        && pair.negated
        && matches!(pair.player, ir::PlayerRef::AbilityController)
        && pair.otherwise.instructions.is_empty()
        && let [part] = pair.cost.parts.as_slice()
        && let Some(cost) = super::cost::resolution_return(part)
        && let [
            ir::Instruction::Effect {
                operation:
                    sacrifice @ ir::Operation::Sacrifice {
                        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                        objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                        choose: None,
                    },
                ..
            },
        ] = pair.then.instructions.as_slice()
    {
        // The payment stage resumes only the unpaid program. Keep the
        // source-control validation inside that program (CR 701.21a).
        if let Some(source) = scope.controlled_source() {
            super::operation::apply(scope, ActionKind::SacrificeObject, vec![source], 1);
        } else {
            super::operation::sacrifice_without_choice(lowering, scope, sacrifice)?;
        }
        scope.payment = Some(crate::ResolutionPaymentSpec {
            cost,
            payer: crate::TriggerPlayer::AbilityController,
            effect_on: crate::ResolutionPaymentOutcome::Declined,
            repetition: vizier_content_magic::ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: Vec::new(),
        });
        return Ok(());
    }
    // The resolution payment stage supplies the chosen number as the one
    // integer parameter. The branch must consume this exact receipt.
    if sole
        && scope.resolution == Resolution::Triggered
        && scope.step_event
        && scope.source_event
        && pair.optional
        && !pair.negated
        && matches!(pair.player, ir::PlayerRef::AbilityController)
        && pair.otherwise.instructions.is_empty()
        && !scope.bindings.announces()
        && scope.payment.is_none()
        && scope.number_choice.is_none()
        && let Some(counter) = payment::source_counter_choice(pair.cost)
    {
        return payment::pay_source_counters(lowering, scope, pair, counter);
    }
    if sole && let Some(result) = moved_token_payment(lowering, scope, operation, pair) {
        return result;
    }
    if sole && let Some(result) = inspection::pay(lowering, scope, pair) {
        return result;
    }
    // A positive PaymentChosen receipt records the controller's choice,
    // including when a replacement changes the draw (CR 118.12).
    if sole
        && scope.resolution == Resolution::Triggered
        && !scope.bindings.announces()
        && !scope.optional_resolution
        && pair.optional
        && !pair.negated
        && matches!(pair.player, ir::PlayerRef::AbilityController)
        && pair.otherwise.instructions.is_empty()
        && let [
            ir::CostPart::Draw {
                count: ir::Expr::Constant(draw),
            },
        ] = pair.cost.parts.as_slice()
        && let [
            ir::Instruction::Effect {
                operation:
                    ir::Operation::Discard {
                        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                        amount: ir::Expr::Constant(discard),
                        random: false,
                    },
                ..
            },
        ] = pair.then.instructions.as_slice()
        && let Some((draw, discard)) = super::sequence::counts(*draw, *discard)
    {
        scope.optional_resolution = true;
        super::sequence::emit_draw_then_discard(scope, draw, discard, false);
        return Ok(());
    }
    if sole && let Some(count) = discard_then_draw(pair) {
        emit_discard_then_draw(scope, count, pair.optional);
        return Ok(());
    }
    // Mandatory sacrifices have no decline path. Only the unavailable
    // outcome can run this continuation, so it observes no moved payment
    // objects. A successful sacrifice ends the program.
    if sole
        && scope.resolution == Resolution::Triggered
        && !pair.optional
        && pair.negated
        && matches!(pair.player, ir::PlayerRef::AbilityController)
        && matches!(pair.cost.parts.as_slice(), [ir::CostPart::Sacrifice { .. }])
    {
        return mandatory_sacrifice(lowering, scope, operation, pair);
    }
    if sole
        && !lowering.payment_in_program
        && scope.resolution == Resolution::Triggered
        && pair.optional
        && (matches!(pair.player, ir::PlayerRef::AbilityController)
            || (matches!(pair.player, ir::PlayerRef::EventSubject)
                && match scope.event_player {
                    super::bindings::EventPlayer::TurnPlayer => !pair.negated,
                    super::bindings::EventPlayer::SpellCaster(outcome) => {
                        payment_forms::counters_the_cast_spell(pair)
                            || pair.negated
                                == (outcome == crate::ResolutionPaymentOutcome::Declined)
                    }
                    super::bindings::EventPlayer::Unavailable
                    | super::bindings::EventPlayer::Available
                    | super::bindings::EventPlayer::DiscardCause(_)
                    | super::bindings::EventPlayer::CaptureOnRead
                    | super::bindings::EventPlayer::Requested
                    | super::bindings::EventPlayer::EntryActor
                    | super::bindings::EventPlayer::ManaActivator { .. }
                    | super::bindings::EventPlayer::ManaRecipient(_)
                    | super::bindings::EventPlayer::Defender(_)
                    | super::bindings::EventPlayer::GroupDefender(_)
                    | super::bindings::EventPlayer::GroupAttacked(_)
                    | super::bindings::EventPlayer::Read(_) => false,
                }
                && matches!(
                    pair.cost.parts.as_slice(),
                    [ir::CostPart::Mana(..) | ir::CostPart::ManaWithX { .. }]
                )
                && matches!(
                    pair.then.instructions.as_slice(),
                    [ir::Instruction::Effect { .. } | ir::Instruction::Optional { .. }]
                )))
        && matches!(
            pair.cost.parts.as_slice(),
            [ir::CostPart::Mana(..)
                | ir::CostPart::ManaWithX { .. }
                | ir::CostPart::Life(ir::Expr::Constant(..))
                | ir::CostPart::Energy(ir::Expr::Constant(..))
                | ir::CostPart::Discard {
                    count: ir::Expr::Constant(..),
                    filter: ir::ObjectFilter::Any,
                    random: false,
                }
                | ir::CostPart::Sacrifice { .. }
                | ir::CostPart::Mill {
                    count: ir::Expr::Constant(..)
                }
                | ir::CostPart::RemoveCounters { .. }]
        )
        && !stage_costs::left_to_the_program(scope, pair.cost)
        // The stage runs one consequence and holds one payment. Another
        // offer pays in the program.
        && pair.otherwise.instructions.is_empty()
        && scope.payment.is_none()
        && (!pair.negated
            || !matches!(
                pair.cost.parts.as_slice(),
                [ir::CostPart::RemoveCounters { .. }]
            ))
    {
        return optional_payment(lowering, scope, operation, pair);
    }
    // The counter action holds its own payment, and no instruction can follow
    // it. A program that goes on pays in its instructions.
    if sole
        && !lowering.payment_in_program
        && let Some((amount, unpaid_mana)) = counter_unless_pays(pair)
    {
        return payment_forms::emit_counter_payment(
            lowering,
            scope,
            operation,
            pair,
            amount,
            unpaid_mana,
        );
    }
    if sole && let Some(result) = super::card_payment::lower(lowering, scope, operation, pair) {
        return result;
    }
    accepted_payment::lower(lowering, scope, pair).unwrap_or_else(|| {
        let gap = if scope.extent == Extent::Step {
            NodeCapability::Engine("a payment as one step of another owner's sequence")
        } else {
            super::cost_gaps::offered(pair.cost)
        };
        Err(lowering.refuse("Operation", operation, gap))
    })
}

/// A resolution object payment supplies the number actually moved. The
/// branch is lowered by its own instruction owners; the deployed payment
/// continuation accepts precisely a source counter proposal using that count.
fn moved_token_payment(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
) -> Option<Lowered<()>> {
    if scope.resolution == Resolution::Triggered
        && pair.optional
        && !pair.negated
        && matches!(pair.player, ir::PlayerRef::AbilityController)
        && pair.otherwise.instructions.is_empty()
        && !scope.bindings.announces()
        && scope.source_event
        && scope.payment.is_none()
        && let [part] = pair.cost.parts.as_slice()
        && let Some(cost) = super::cost::created_token_exile(part)
    {
        return Some(pay_moved_tokens(lowering, scope, operation, pair, cost));
    }
    None
}

fn pay_moved_tokens(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
    cost: crate::ResolutionPaymentCostSpec,
) -> Lowered<()> {
    let source = scope.source().ok_or_else(|| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("payment source"),
        )
    })?;
    scope.moved_payment_count = Some((pair.receipt, None));
    let lowered = branch(lowering, scope, "then", pair.then);
    let receipt = scope.moved_payment_count.take();
    let operations = lowered?;
    let valid = if let (
        Some((_, Some(amount))),
        [
            Operation::ConstInt { out: kind, .. },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs,
            },
        ],
    ) = (receipt, operations.as_slice())
    {
        inputs.as_slice() == [source, *kind, amount]
    } else {
        false
    };
    if !valid {
        return Err(lowering.refuse(
            "Program",
            pair.then,
            NodeCapability::Engine("moved payment counter continuation"),
        ));
    }
    for operation in operations {
        scope.emitter.push(operation);
    }
    scope.payment = Some(crate::ResolutionPaymentSpec {
        cost,
        payer: crate::TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    Ok(())
}

/// A mandatory sacrifice that cannot be made takes the unpaid branch.
/// A single choice can exclude the source; larger choices use the existing
/// mandatory object-group payment and must satisfy its selection restrictions.
fn mandatory_sacrifice(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
) -> Lowered<()> {
    if !pair.otherwise.instructions.is_empty() || pair.then.instructions.is_empty() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("payment shape"),
        ));
    }
    let [part @ ir::CostPart::Sacrifice { objects, choose }] = pair.cost.parts.as_slice() else {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Slot("payment cost")));
    };
    if let Some(choose @ ir::Count::Exactly(ir::Expr::Constant(1))) = choose {
        let mut sacrifice = lowering.field("cost", |lowering| {
            super::cost::optional_sacrifice(
                lowering,
                part,
                objects,
                choose,
                crate::ResolutionSacrificeOutcome::Unavailable,
            )
        })?;
        sacrifice.minimum = 1;
        payment_effect(lowering, scope, operation, pair.then, false, false)?;
        scope.controller_sacrifice = Some(Box::new(sacrifice));
        return Ok(());
    }
    let mut cost = lowering.field("cost", |lowering| {
        super::cost::resolution_sacrifice(lowering, part, objects, choose.as_ref())
    })?;
    if let crate::ResolutionPaymentCostSpec::MoveSelectedPermanents { mandatory, .. } = &mut cost {
        *mandatory = true;
    } else {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Slot("payment cost")));
    }
    payment_effect(lowering, scope, operation, pair.then, false, false)?;
    if scope.unpaid_opponent_control {
        let crate::ResolutionPaymentCostSpec::MoveSelectedPermanents {
            selection,
            minimum,
            maximum,
            ..
        } = &mut cost
        else {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Slot("opponent control payment"),
            ));
        };
        if selection.permanent_types.is_empty()
            && matches!(selection.required_subtypes.as_slice(), [name] if matches!(name.as_str(), "Plains" | "Island" | "Swamp" | "Mountain" | "Forest"))
        {
            selection.permanent_types.push(crate::PermanentType::Land);
        }
        if selection.permanent_types != [crate::PermanentType::Land]
            || selection.required_subtypes.len() != 1
            || *minimum == 0
            || minimum != maximum
            || selection.controller != Some(crate::TriggerPlayer::AbilityController)
            || selection.color.is_some()
            || selection.tapped.is_some()
            || !selection.excluded_keywords.is_empty()
            || selection.creator.is_some()
            || selection.object.is_some()
        {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Slot("opponent control payment"),
            ));
        }
    }
    scope.payment = Some(crate::ResolutionPaymentSpec {
        cost,
        payer: crate::TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Declined,
        repetition: vizier_content_magic::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    Ok(())
}

/// Rules 118.12 and 608.2c. The controller pays as the trigger
/// resolves. The program holds the effect alone. The catalog payment
/// chooses whether to run it on payment ("if you do") or decline
/// ("unless you pay"). The effect cannot wait for another decision.
fn optional_payment(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering, slot| {
        Err(lowering.refuse("Operation", operation, NodeCapability::Slot(slot)))
    };
    if !pair.otherwise.instructions.is_empty()
        || pair.then.instructions.is_empty()
        || scope.payment.is_some()
    {
        return refuse(lowering, "payment shape");
    }
    if scope.life_loss_repeat == Some(super::bindings::LifeLossRepeat::Start)
        && (!pair.negated
            || !pair.optional
            || !matches!(pair.player, ir::PlayerRef::AbilityController)
            || !matches!(
                pair.cost.parts.as_slice(),
                [ir::CostPart::Discard {
                    count: ir::Expr::Constant(1),
                    filter: ir::ObjectFilter::Any,
                    random: false,
                }]
            ))
    {
        return refuse(lowering, "repeated payment operands");
    }
    let divided = scope.source_entry && scope.bindings.division.is_some();
    if let [
        ir::CostPart::Sacrifice {
            objects: ir::ObjectSet::One(ir::ObjectRef::Source),
            choose: None,
        },
    ] = pair.cost.parts.as_slice()
    {
        let outcome = if pair.negated {
            crate::ResolutionSacrificeOutcome::DeclinedOrUnavailable
        } else {
            crate::ResolutionSacrificeOutcome::Sacrificed
        };
        let outer = std::mem::replace(&mut scope.paid_source_sacrifice, !pair.negated);
        let waited = std::mem::take(&mut scope.branch_decision);
        let emitter = scope.emitter.clone();
        let effect = payment_effect(lowering, scope, operation, pair.then, !pair.negated, false);
        let waits = std::mem::replace(&mut scope.branch_decision, waited);
        scope.paid_source_sacrifice = outer;
        effect?;
        // The sacrifice stage runs a program that never waits. An effect that
        // waits needs the sacrifice as an instruction of its own program.
        if waits {
            scope.emitter.restore_body(&emitter);
            return accepted_payment::lower(lowering, scope, pair).unwrap_or_else(|| {
                let gap = super::cost_gaps::offered(pair.cost);
                Err(lowering.refuse("Operation", operation, gap))
            });
        }
        if lowering.exile.paid_return() {
            // The retained-exile procedure commits the sacrifice itself.
            // The trigger offers just the one decision to take that action.
            scope.optional_resolution = true;
            return Ok(());
        }
        scope.controller_sacrifice = Some(Box::new(crate::ResolutionSacrificeSpec {
            unless_opponent_counters: None,
            predicate: crate::TargetSpecPredicate::Permanent,
            controller: crate::TriggerPlayer::AbilityController,
            chooser: crate::ResolutionSacrificeChooser::Controller,
            exclude_source: false,
            source_only: true,
            minimum: 0,
            effect_on: outcome,
        }));
        return Ok(());
    }
    if (pair.negated || divided)
        && let [
            part @ ir::CostPart::Sacrifice {
                objects,
                choose: Some(choose @ ir::Count::Exactly(ir::Expr::Constant(1))),
            },
        ] = pair.cost.parts.as_slice()
    {
        let sacrifice = lowering.field("cost", |lowering| {
            let outcome = if pair.negated {
                crate::ResolutionSacrificeOutcome::DeclinedOrUnavailable
            } else {
                crate::ResolutionSacrificeOutcome::Sacrificed
            };
            super::cost::optional_sacrifice(lowering, part, objects, choose, outcome)
        })?;
        payment_effect(lowering, scope, operation, pair.then, false, false)?;
        scope.controller_sacrifice = Some(Box::new(sacrifice));
        return Ok(());
    }
    let payer = if matches!(pair.player, ir::PlayerRef::EventSubject) {
        match scope.event_player {
            super::bindings::EventPlayer::TurnPlayer => crate::TriggerPlayer::ActivePlayer,
            super::bindings::EventPlayer::SpellCaster(_) => {
                // Fixed payment metadata already binds the caster. The
                // optional draw reads only the controller of the trigger.
                if !matches!(pair.cost.parts.as_slice(), [ir::CostPart::ManaWithX { .. }])
                    && !matches!(
                        pair.then.instructions.as_slice(),
                        [ir::Instruction::Optional { .. }]
                    )
                    && !payment_forms::counters_the_cast_spell(pair)
                {
                    super::players::lower_player(lowering, scope, pair.player)?;
                }
                crate::TriggerPlayer::SubjectController
            }
            super::bindings::EventPlayer::Unavailable
            | super::bindings::EventPlayer::Available
            | super::bindings::EventPlayer::DiscardCause(_)
            | super::bindings::EventPlayer::CaptureOnRead
            | super::bindings::EventPlayer::Requested
            | super::bindings::EventPlayer::EntryActor
            | super::bindings::EventPlayer::ManaActivator { .. }
            | super::bindings::EventPlayer::ManaRecipient(_)
            | super::bindings::EventPlayer::Defender(_)
            | super::bindings::EventPlayer::GroupDefender(_)
            | super::bindings::EventPlayer::GroupAttacked(_)
            | super::bindings::EventPlayer::Read(_) => return refuse(lowering, "payment payer"),
        }
    } else {
        crate::TriggerPlayer::AbilityController
    };
    let cost = match pair.cost.parts.as_slice() {
        [ir::CostPart::Mana(symbols)] => {
            let cost = payment::fixed_mana(lowering, operation, symbols)?;
            crate::ResolutionPaymentCostSpec::Fixed(cost)
        }
        [part @ ir::CostPart::ManaWithX { .. }]
            if payment::source_power_mana(part)
                && matches!(pair.player, ir::PlayerRef::EventSubject)
                && pair.negated
                && matches!(
                    scope.event_player,
                    super::bindings::EventPlayer::SpellCaster(
                        crate::ResolutionPaymentOutcome::Declined
                    )
                ) =>
        {
            crate::ResolutionPaymentCostSpec::DynamicGeneric(
                crate::ResolutionNumberExpressionSpec::SourcePower,
            )
        }
        [
            ir::CostPart::Discard {
                count: ir::Expr::Constant(count),
                filter: ir::ObjectFilter::Any,
                random: false,
            },
        ] => {
            let Some(count) = u16::try_from(*count).ok().filter(|n| *n > 0) else {
                return refuse(lowering, "payment cost");
            };
            crate::ResolutionPaymentCostSpec::DiscardCards { count }
        }
        [
            ir::CostPart::Mill {
                count: ir::Expr::Constant(count),
            },
        ] => {
            let Some(count) = u16::try_from(*count)
                .ok()
                .filter(|count| (1..=MAXIMUM_BOUNDED_ITEMS).contains(count))
            else {
                return refuse(lowering, "payment cost");
            };
            crate::ResolutionPaymentCostSpec::MillCards { count }
        }
        [ir::CostPart::Energy(ir::Expr::Constant(amount))] => {
            let Some(amount) = u16::try_from(*amount).ok().filter(|amount| *amount > 0) else {
                return refuse(lowering, "payment cost");
            };
            crate::ResolutionPaymentCostSpec::FixedPlayerCounters {
                counter: crate::CounterKind::Energy,
                amount,
            }
        }
        [ir::CostPart::Life(ir::Expr::Constant(amount))] => {
            let Some(amount) = u16::try_from(*amount).ok().filter(|amount| *amount > 0) else {
                return refuse(lowering, "payment cost");
            };
            crate::ResolutionPaymentCostSpec::Life { amount }
        }
        [part @ ir::CostPart::Sacrifice { objects, choose }] => lowering
            .field("cost", |lowering| {
                super::cost::resolution_sacrifice(lowering, part, objects, choose.as_ref())
            })?,
        [part @ ir::CostPart::RemoveCounters { removals }] => {
            let cost = super::cost::lower_counters(lowering, part, removals)?;
            crate::ResolutionPaymentCostSpec::SourceCounters {
                counter: cost.counter,
                amount: crate::ResolutionNumberExpression::Constant(i64::from(cost.count)),
            }
        }
        // The ability defines this X, so the general payment reads it.
        [ir::CostPart::ManaWithX { x: Some(_), .. }] => {
            return accepted_payment::lower(lowering, scope, pair)
                .unwrap_or_else(|| refuse(lowering, "payment cost"));
        }
        _ => return refuse(lowering, "payment cost"),
    };
    // The runtime resumes a fixed declined payment with a separate optional
    // draw decision. No other nested decision has this continuation contract.
    if pair.negated
        && matches!(&cost, crate::ResolutionPaymentCostSpec::Fixed(_))
        && let [instruction @ ir::Instruction::Optional { decider, body }] =
            pair.then.instructions.as_slice()
        && matches!(decider, ir::PlayerRef::AbilityController)
        && matches!(
            body.instructions.as_slice(),
            [ir::Instruction::Effect {
                operation: ir::Operation::Draw {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    amount: ir::Expr::Constant(1..),
                },
                ..
            }]
        )
    {
        lower_optional(lowering, scope, instruction, decider, body, true)?;
    } else if matches!(payer, crate::TriggerPlayer::AbilityController)
        && !pair.negated
        && matches!(&cost, crate::ResolutionPaymentCostSpec::Fixed(_))
        && payment_targets::emit_effect(scope, pair.then)
    {
        // The target was announced before the payment decision.
    } else {
        let blight_continuation = pair.negated
            && matches!(payer, crate::TriggerPlayer::AbilityController)
            && matches!(&cost, crate::ResolutionPaymentCostSpec::Fixed(_));
        let combat_payment = blight_continuation && scope.beginning_combat;
        scope.declined_combat_payment = combat_payment;
        let effect = payment_effect(
            lowering,
            scope,
            operation,
            pair.then,
            false,
            blight_continuation,
        );
        scope.declined_combat_payment = false;
        effect?;
    }
    scope.payment = Some(crate::ResolutionPaymentSpec {
        cost,
        payer,
        effect_on: if pair.negated {
            crate::ResolutionPaymentOutcome::Declined
        } else {
            crate::ResolutionPaymentOutcome::Paid
        },
        repetition: vizier_content_magic::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    if scope.life_loss_repeat == Some(super::bindings::LifeLossRepeat::Start) {
        scope.life_loss_repeat = Some(super::bindings::LifeLossRepeat::Payment);
    }
    Ok(())
}

pub(super) fn payment_effect(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &ir::Program,
    allow_sacrifice_discard: bool,
    allow_blight: bool,
) -> Lowered<()> {
    if let Some((regeneration, amount)) = super::guarded::source_destroyed_damage(effect)
        && let Some(source) = scope.source()
    {
        let controller = scope.controller();
        let allowed = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::ConstBool {
            out: allowed,
            value: regeneration,
        });
        let amount = scope.emitter.constant(amount);
        super::operation::apply(
            scope,
            ActionKind::DamageControllerWhenSourceDestroyed,
            vec![source, controller, allowed, amount],
            1,
        );
        return Ok(());
    }
    // Only the unblocked attacker supplies a defending player for this
    // private discard continuation. Damage to a player binds a different
    // event operand. The sacrifice commits before the discard decision.
    let sacrifice_discard = allow_sacrifice_discard
        && matches!(
            scope.event_player,
            super::bindings::EventPlayer::Defender(_)
        )
        && matches!(operation,
        ir::Operation::PayCost { optional: true, cost, .. }
        if matches!(cost.parts.as_slice(), [ir::CostPart::Sacrifice {
            objects: ir::ObjectSet::One(ir::ObjectRef::Source), choose: None,
        }]))
        && matches!(
            effect.instructions.as_slice(),
            [ir::Instruction::Effect {
                operation: ir::Operation::Discard {
                    players: ir::PlayerSet::One(ir::PlayerRef::DefendingPlayerOf(source)),
                    amount: ir::Expr::Constant(count @ 2..),
                    random: false,
                },
                ..
            }] if matches!(source.as_ref(), ir::ObjectRef::Source)
                && *count <= i64::from(MAXIMUM_BOUNDED_ITEMS)
        );
    let mut operations = if sacrifice_discard {
        scope.emitter.open_block();
        let result = lowering.field("then", |lowering| {
            body::lower_program(lowering, scope, effect)
        });
        let operations = scope.emitter.close_block();
        result?;
        if operations.iter().filter(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::TargetHandDiscardByChooser, .. })).count() != 1
            || operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind, .. } if *kind != ActionKind::TargetHandDiscardByChooser))
        {
            return Err(lowering.refuse("Program", effect, NodeCapability::Engine("sacrifice discard continuation")));
        }
        operations
    } else if allow_blight && scope.emitter.body_is_empty() {
        // The payment is resolved before this independent continuation. Admit
        // a suspension only when the runtime can reconstruct the whole program.
        scope.emitter.open_block();
        let result = lowering.field("then", |lowering| {
            body::lower_program(lowering, scope, effect)
        });
        let operations = scope.emitter.close_block();
        result?;
        if let Some(slot) = unsupported_in_branch(&operations)
            && !scope.combat_pair_scheduled
        {
            let mut candidate = scope.emitter.clone();
            for op in &operations {
                candidate.push(op.clone());
            }
            if vizier_content_magic::decode_blight(
                &candidate.finish(vizier_rules::ProgramKind::TriggerResolution),
            )
            .is_none()
            {
                return Err(lowering.refuse("Program", effect, NodeCapability::Engine(slot)));
            }
        }
        operations
    } else {
        branch(lowering, scope, "then", effect)?
    };
    if scope.unpaid_opponent_control {
        let valid = !allow_sacrifice_discard
            && !allow_blight
            && matches!(
                operation,
                ir::Operation::PayCost {
                    player: ir::PlayerRef::AbilityController,
                    optional: false,
                    ..
                }
            )
            && scope.source().is_some_and(|source| {
                matches!(operations.as_slice(),
                [Operation::ConstBool { out, value: true },
                 Operation::ProposeEvent { kind: ProposalKind::TapState, inputs }]
                if inputs.as_slice() == [source, *out])
            })
            && scope.emitter.replace_lone_tap_proposal();
        if !valid {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("opponent control unpaid prefix"),
            ));
        }
        return Ok(());
    }
    // The deployed payment/sacrifice continuation performs this source tap
    // before asking the opponent for a permanent (including an empty choice).
    // No other branch program can be moved across that choice.
    let staged_opponent_sacrifice = allow_blight
        && scope.opponent_sacrifice_pending
        && matches!(
            operation,
            ir::Operation::PayCost {
                player: ir::PlayerRef::AbilityController,
                optional: true,
                ..
            }
        )
        && scope.source().is_some_and(|source| {
            matches!(operations.as_slice(),
                [Operation::ConstBool { out, value: true },
                 Operation::ProposeEvent { kind: vizier_rules::ProposalKind::TapState, inputs }]
                if inputs.as_slice() == [source, *out])
        })
        && scope.emitter.replace_lone_tap_proposal();
    if scope.opponent_sacrifice_pending && !staged_opponent_sacrifice {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("opponent sacrifice continuation"),
        ));
    }
    if staged_opponent_sacrifice {
        scope.opponent_sacrifice_pending = false;
        if let Operation::ProposeEvent { inputs, .. } = &operations[1] {
            let inputs = inputs.clone();
            operations[1] = Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            };
            scope
                .emitter
                .require(Capability::CoreAction(ActionKind::SetObjectTapped));
            for capability in ActionKind::SetObjectTapped.contract().required_capabilities {
                scope.emitter.require(*capability);
            }
        }
    }
    if scope.optional_resolution
        || scope.object_choice.is_some()
        || scope.payment.is_some()
        || (scope.controller_sacrifice.is_some()
            && !staged_opponent_sacrifice
            && scope.life_loss_repeat != Some(super::bindings::LifeLossRepeat::Start))
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("a payment inside another payment decision"),
        ));
    }
    for operation in operations {
        scope.emitter.push(operation);
    }
    Ok(())
}

#[cfg(test)]
#[path = "flow_payment_tests.rs"]
mod payment_tests;

#[cfg(test)]
#[path = "flow_condition_tests.rs"]
mod condition_tests;

#[cfg(test)]
#[path = "upkeep_receipt_tests.rs"]
mod upkeep_receipt_tests;

/// Bind the receipt tested against the entering source’s cast X.
pub(super) fn entry_exile_condition(condition: &ir::Condition) -> Option<u32> {
    let ir::Condition::Compare {
        left,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value: ir::Expr::CastX(ir::ObjectRef::Source),
            },
    } = condition
    else {
        return None;
    };
    super::objects::entry_exile_receipt(left, false)
}
fn sacrifice_if(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
    receipt: u32,
) -> Lowered<()> {
    let ir::Condition::ObjectMatches {
        object:
            ir::ObjectRef::Result {
                result,
                index: 0,
                phase: ir::ObjectPhase::Before,
            },
        filter: ir::ObjectFilter::Subtype(kind),
    } = condition
    else {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Binding("sacrifice receipt subtype"),
        ));
    };
    let subtype = super::vocabulary::land_subtype_name(kind);
    if result.0 != receipt
        || !scope.final_step
        || !otherwise.instructions.is_empty()
        || subtype.is_none()
    {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Binding("sacrifice receipt subtype"),
        ));
    }
    scope.sacrifice_subtype = subtype;
    let extent = scope.extent;
    scope.extent = Extent::Whole;
    let result = lowering.field("then", |lowering| {
        body::lower_program(lowering, scope, then)
    });
    scope.extent = extent;
    result?;
    if scope.sacrifice_subtype.take().is_some() || !scope.emitter.is_sole_program() {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Binding("sacrifice subtype consumer"),
        ));
    }
    Ok(())
}

/// Read cast origin independently of the operations guarded by the test.
pub(super) fn energy_cast_condition(condition: &ir::Condition) -> bool {
    matches!(
        condition,
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::Cast {
                by: Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
                from: Some(ir::ZoneScope::Players {
                    zone: ir::EventZone::Hand,
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController)
                }),
            },
        }
    )
}

/// Lower control nodes to facts; nested bodies are traversed by the body owner.
pub(super) fn energy_cast_fact(
    instruction: &ir::Instruction,
) -> Option<super::bindings::EnergyCastFact> {
    use super::bindings::EnergyCastFact;
    if let ir::Instruction::If {
        condition,
        then,
        otherwise,
    } = instruction
        && energy_cast_condition(condition)
    {
        return Some(EnergyCastFact::CastFromHand {
            then: super::body::energy_cast_facts(then)?,
            otherwise: super::body::energy_cast_facts(otherwise)?,
        });
    }
    if let ir::Instruction::Optional {
        decider: ir::PlayerRef::AbilityController,
        body,
    } = instruction
    {
        return Some(EnergyCastFact::OptionalController(
            super::body::energy_cast_facts(body)?,
        ));
    }
    None
}

#[cfg(test)]
#[path = "flow_source_acquisition_history_tests.rs"]
mod source_acquisition_history_tests;

#[cfg(test)]
#[path = "flow_observed_mana_tests.rs"]
mod observed_mana_tests;

fn library_branch(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    if let Some(receipt) = scope.milled_creatures.take() {
        return Some(super::mill_walk::conditional(
            lowering,
            scope,
            receipt,
            instruction,
        ));
    }
    scope.named_top.as_ref()?;
    Some(super::named_top::conditional(lowering, scope, instruction))
}

#[path = "recipient_riders.rs"]
mod recipient_riders;

#[path = "counter_payment.rs"]
mod counter_payment;
use counter_payment::amass_tail;

#[path = "flow_source_subtype.rs"]
mod source_subtype;

#[path = "flow_aura_return.rs"]
mod aura_return;
pub(super) use aura_return::aura_return_fact;
