//! A reflexive trigger, "When you do, ..." (rules 603.12 and 603.12a).
//!
//! The instruction is ordinary. Reaching it, or the receipt of the result it
//! names (`receipt.rs`), is the event. The ability is a linked child of the
//! resolving ability with its own scope, so its modes and targets are chosen
//! when it is put on the stack (603.3c and 603.3d). It reads a number of the
//! first ability (`receipt_value.rs`) and the object of its event only as a
//! capture (608.2h). The engine queues the child as it is created instead of
//! arming it.
//!
//! A payment is different: the engine resolves a payment together with what
//! tests it. A reflexive trigger that names a payment is that test.
//!
//! Work: one creation and one receipt for each instruction.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, DurationKind, Operation, Register, ValueType,
};

use super::bindings::{EventAmount, EventPlayer, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::event_subject::{self, ObservedPermanent};
use super::frame::{NodeAbility, NodeBody, NodeTriggered, payment_reflexive};
use super::receipt_value::{self, Lifted, Lifting};
use super::{flow, group, object_refs, objects, players, receipt, token_receipt};

/// The payment that `instruction` makes, when `next` is the reflexive trigger
/// that names it.
fn names_payment<'a>(
    instruction: &'a ir::Instruction,
    next: &'a ir::Instruction,
) -> Option<(ir::ResultId, &'a ir::Operation)> {
    let ir::Instruction::Effect {
        result: paid,
        operation: ir::Operation::PayCost { .. },
    } = instruction
    else {
        return None;
    };
    let ir::Instruction::Effect {
        operation:
            reflexive @ ir::Operation::ReflexiveTrigger {
                performed: Some(performed),
                ..
            },
        ..
    } = next
    else {
        return None;
    };
    (paid.0 != u32::MAX && performed.0 == paid.0).then_some((ir::ResultId(paid.0), reflexive))
}

// To be replaced by the general choice rule: a "may" as a yes/no step and its body.
/// "[Pay]. When you do, ..." as the payment and its test: the reflexive
/// trigger is reached only if the payment was made (CR 118.12).
pub(super) fn payment_test(
    instructions: &[ir::Instruction],
    index: usize,
) -> Option<Vec<ir::Instruction>> {
    let (paid, reflexive) = names_payment(instructions.get(index)?, instructions.get(index + 1)?)?;
    let ir::Operation::ReflexiveTrigger {
        performed: _,
        condition,
        announcement,
        body,
    } = reflexive
    else {
        return None;
    };
    let mut rewritten = instructions.to_vec();
    rewritten[index + 1] = ir::Instruction::If {
        condition: ir::Condition::PaymentChosen(paid),
        then: ir::Program {
            instructions: vec![ir::Instruction::Effect {
                result: ir::ResultId(u32::MAX),
                operation: ir::Operation::ReflexiveTrigger {
                    performed: None,
                    condition: condition.clone(),
                    announcement: announcement.clone(),
                    body: body.clone(),
                },
            }],
        },
        otherwise: ir::Program {
            instructions: Vec::new(),
        },
    };
    Some(rewritten)
}

// To be replaced by the general choice rule: a "may" as a yes/no step and its body.
/// "You may [pay]. When you do, ..." offers the payment itself: the option
/// around the two instructions is the option to pay.
pub(super) fn offered_payment(body: &ir::Program) -> Option<Vec<ir::Instruction>> {
    let [first, next] = body.instructions.as_slice() else {
        return None;
    };
    names_payment(first, next)?;
    let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::PayCost {
                player: player @ ir::PlayerRef::AbilityController,
                cost,
                optional: false,
            },
    } = first
    else {
        return None;
    };
    Some(vec![
        ir::Instruction::Effect {
            result: ir::ResultId(result.0),
            operation: ir::Operation::PayCost {
                player: player.clone(),
                cost: cost.clone(),
                optional: true,
            },
        },
        next.clone(),
    ])
}

/// "You may remove two counters. When you do, ..." and "you may blight".
/// Nothing reports whether such an instruction was done, and the engine does it in part when it cannot do all of it,
/// so it is offered as the cost that it is, which is paid in full or not at
/// all (rules 118.3, 118.12 and 608.2d).
pub(super) fn offered_action(body: &ir::Program) -> Option<Vec<ir::Instruction>> {
    let [first, next] = body.instructions.as_slice() else {
        return None;
    };
    let ir::Instruction::Effect { result, operation } = first else {
        return None;
    };
    let ir::Instruction::Effect {
        operation:
            ir::Operation::ReflexiveTrigger {
                performed: Some(performed),
                ..
            },
        ..
    } = next
    else {
        return None;
    };
    if result.0 == u32::MAX || performed.0 != result.0 {
        return None;
    }
    let part = if let ir::Operation::RemoveCounters { removals } = operation
        && !removals.is_empty()
        && removals.iter().all(fixed_of_your_own)
    {
        ir::CostPart::RemoveCounters {
            removals: removals.clone(),
        }
    } else if let ir::Operation::Keyword {
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        action: ir::KeywordAction::Blight { amount },
    } = operation
        && matches!(amount, ir::Expr::Constant(1..))
    {
        ir::CostPart::Keyword {
            action: ir::CostKeyword::Blight,
            amount: Some(amount.clone()),
        }
    } else {
        return None;
    };
    Some(vec![
        ir::Instruction::Effect {
            result: ir::ResultId(result.0),
            operation: ir::Operation::PayCost {
                player: ir::PlayerRef::AbilityController,
                cost: ir::Cost { parts: vec![part] },
                optional: true,
            },
        },
        next.clone(),
    ])
}

/// A removal of a fixed number that the controller does.
fn fixed_of_your_own(removal: &ir::CounterRemoval) -> bool {
    matches!(removal.player, ir::PlayerRef::AbilityController)
        && removal.selection.is_none()
        && matches!(
            removal.amount,
            ir::CounterAmount::Count(ir::Count::Exactly(ir::Expr::Constant(1..)))
        )
}

/// Lower one reflexive trigger.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    created(lowering, scope, operation, None)
}

/// What shows that the event of a reflexive trigger happened, when no
/// instruction result of the trigger names it.
#[derive(Clone, Copy)]
enum Given {
    /// It happened when the set is not empty.
    Set(Register),
    /// It happened when the instruction dealt this much excess damage.
    Excess(Register),
}

/// "It deals 7 damage to target creature. When it deals excess damage this
/// way, ..." (rules 120.10 and 603.12). The damage goes to one recipient.
pub(super) fn after_excess(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Option<Lowered<()>> {
    let ir::Operation::WithReflexive {
        action,
        when: ir::ReflexiveWhen::ExcessDamage(None),
        body,
    } = operation
    else {
        return None;
    };
    // The grammar gives the body with its own targets as a spell ability.
    let ir::Operand::Ability(ability) = body.as_ref() else {
        return None;
    };
    let ir::Ability::Spell { announcement, body } = ability.as_ref() else {
        return None;
    };
    let reflexive = ir::Operation::ReflexiveTrigger {
        performed: None,
        condition: None,
        announcement: announcement.clone(),
        body: body.clone(),
    };
    Some(excess_of(lowering, scope, &reflexive, action))
}

fn excess_of(
    lowering: &mut Lowering,
    scope: &mut Scope,
    reflexive: &ir::Operation,
    action: &ir::Operation,
) -> Lowered<()> {
    let mark = scope.emitter.mark();
    lowering.field("action", |lowering| {
        super::operation::lower_operation(lowering, scope, action)
    })?;
    let Some(excess) = super::damage_results::excess_since(scope, mark) else {
        return Err(refuse(lowering, reflexive, "damage of the first ability"));
    };
    created(lowering, scope, reflexive, Some(Given::Excess(excess)))
}

/// The reflexive trigger of a body alone: its event is given.
fn plain(body: &ir::Program) -> ir::Operation {
    ir::Operation::ReflexiveTrigger {
        performed: None,
        condition: None,
        announcement: ir::Announcement {
            targets: Vec::new(),
            modes: None,
        },
        body: body.clone(),
    }
}

/// "Target opponent gains control of it. When they do, ..." (rule 603.12).
/// The event is that the player now controls the object. An object or a
/// player that is no longer a legal target leaves nothing to find.
pub(super) fn after_control(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    action: &ir::Operation,
    body: &ir::Program,
) -> Lowered<()> {
    let ir::Operation::GiveControl {
        players,
        objects: ir::ObjectSet::One(object),
        until: None,
    } = action
    else {
        return Err(refuse(lowering, operation, "reflexive control change"));
    };
    lowering.field("action", |lowering| {
        super::operation::lower_operation(lowering, scope, action)
    })?;
    let controlled = ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(vec![
            ir::ObjectFilter::SameObject(object.clone()),
            ir::ObjectFilter::ControlledBy(players.clone()),
        ]),
    };
    let objects::Objects::Set(set, _) = objects::lower_objects(lowering, scope, &controlled)?
    else {
        return Err(refuse(lowering, operation, "reflexive control change"));
    };
    created(lowering, scope, &plain(body), Some(Given::Set(set)))
}

/// The numbered result that a condition reads, and its test.
type ReceiptTest<'a> = (u32, receipt::Test<'a>);

/// The test of the receipt, and the intervening "if" that is left.
fn receipt_test<'a>(
    lowering: &mut Lowering,
    scope: &Scope,
    operation: &ir::Operation,
    condition: Option<&'a ir::Condition>,
    named: Option<u32>,
) -> Lowered<(Option<ReceiptTest<'a>>, Option<&'a ir::Condition>)> {
    let unfiltered = named.map(|result| (result, receipt::Test::Performed(None)));
    Ok(
        match condition.map(|condition| {
            let read = receipt::tested(scope, condition);
            (condition, read)
        }) {
            None => (unfiltered, None),
            Some((_, Some((read, filter)))) => {
                if named.is_some_and(|named| named != read) {
                    return Err(refuse(
                        lowering,
                        operation,
                        "reflexive intervening condition",
                    ));
                }
                (Some((read, filter)), None)
            }
            Some((condition, None)) => (unfiltered, Some(condition)),
        },
    )
}

/// How the ability learns that the instruction happened.
fn performance(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    (test, given): (Option<(u32, receipt::Test<'_>)>, Option<Given>),
    reads: bool,
) -> Lowered<Option<receipt::Performed>> {
    Ok(match test {
        Some((_, receipt::Test::Revealed(set))) => Some(receipt::when_not_empty(scope, set)),
        Some((result, receipt::Test::Performed(filter))) => {
            let Some(performed) = receipt::performed(lowering, scope, result, filter, reads) else {
                return Err(refuse(lowering, operation, "reflexive performed result"));
            };
            Some(performed?)
        }
        None => given.map(|given| match given {
            Given::Set(set) => receipt::when_not_empty(scope, set),
            Given::Excess(excess) => receipt::when_positive(scope, excess),
        }),
    })
}

/// The paid count that only the announcement of a mode reads.
fn paid_mode_count(
    lowering: &mut Lowering,
    scope: &Scope,
    operation: &ir::Operation,
    child: &NodeBody,
    (named, reads_object): (Option<u32>, bool),
    numbers: &mut Vec<Lifted>,
) -> Lowered<()> {
    // A count used only at announcement is a public capture, not a
    // parameter of a mode's resolution program.
    if let Some(crate::ModeCountTestSpec::PaidTimes(_)) = child
        .modes
        .as_ref()
        .and_then(|modes| modes.maximum_condition.as_ref())
        .map(|count| &count.test)
    {
        if !numbers.is_empty()
            || reads_object
            || child.observed_permanent.is_some()
            || child.event_player.is_some()
        {
            return Err(refuse(
                lowering,
                operation,
                "other captures beside a paid mode count",
            ));
        }
        let paid = named
            .and_then(|id| scope.paid_amounts.get(&id))
            .ok_or_else(|| refuse(lowering, operation, "paid mode count"))?;
        numbers.push(Lifted::Computed(*paid));
    }
    Ok(())
}

/// "When damage is prevented this way" in the body of a prevention: the body
/// runs only for a prevention, which is the event (rules 603.12 and 615.5).
fn prevention(scope: &Scope, named: Option<u32>) -> Option<u32> {
    match scope.damage_amount {
        EventAmount::Prevented { result, .. } if named == Some(result) => Some(result),
        EventAmount::Prevented { .. }
        | EventAmount::Unavailable
        | EventAmount::Available
        | EventAmount::Counted
        | EventAmount::SeveralPlayers
        | EventAmount::PlayerCount(_)
        | EventAmount::Unstored(_)
        | EventAmount::Read(_) => None,
    }
}

/// The instruction whose receipt the trigger can read. "Roll a die. When you
/// do": a roll always happens (rule 706.2), and it moves nothing that a
/// receipt could name. The mana of an activation does neither.
fn named_result(scope: &Scope, performed: Option<&ir::ResultId>) -> Option<u32> {
    performed
        .map(|result| result.0)
        .filter(|named| !scope.die_rolls.results().any(|(id, _)| id == *named))
        .filter(|named| !(of_activation(scope) && scope.mana_result == Some(*named)))
}

/// `given` shows an event that no instruction result names. Such a creator of
/// a set can have several targets, because the event cannot happen unless each
/// of them is legal.
fn created(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    given: Option<Given>,
) -> Lowered<()> {
    if scope.evidence_receipt.is_some() {
        return payment_reflexive::consume_evidence(lowering, scope, operation);
    }
    let ir::Operation::ReflexiveTrigger {
        performed,
        condition,
        announcement,
        body,
    } = operation
    else {
        return Err(refuse(lowering, operation, "reflexive trigger"));
    };
    // A condition that reads the receipt says which objects count. It is
    // tested as the trigger is created. Each other condition is an intervening
    // "if": tested as the trigger is created and again as it resolves
    // (rule 603.4).
    let named = named_result(scope, performed.as_ref());
    // What the text says of prevented damage is tested once, here.
    let prevented = prevention(scope, named);
    if let Some(result) = prevented {
        let amount = super::values::prevented_amount(scope, result);
        scope.paid_amounts.insert(result, amount);
    }
    let (of_event, condition, named) = if prevented.is_some() {
        (condition.as_ref(), None, None)
    } else {
        (None, condition.as_ref(), named)
    };
    let amassed = super::amass_result::read_by(scope, operation)
        .filter(|&result| named.is_none_or(|named| named == result));
    let named = named.or(amassed);
    let (test, intervening) = receipt_test(lowering, scope, operation, condition, named)?;
    let several = matches!(given, Some(Given::Set(_)));
    check_creator(lowering, scope, operation, several)?;
    // The ability triggers for each token that was created as described.
    let tokens = if let Some((result, receipt::Test::Performed(None))) = test {
        token_receipt::described(lowering, scope, result).transpose()?
    } else {
        None
    };
    // The reflexive ability can read numbers of what the instruction moved.
    let outer = lowering.lifting.take();
    let mut readable = readable(scope, test, given);
    readable.token = tokens.is_some();
    lowering.lifting = Some(readable);
    let lowered = payment_reflexive::child(
        lowering,
        announcement,
        body,
        event_subject::inheritable(scope),
        scope.event_player != EventPlayer::Unavailable,
        scope.event_is_source,
    );
    let lifted = std::mem::replace(&mut lowering.lifting, outer);
    let (mut trigger, child) = lowered?;
    // The clause of the ability, which the engine reads again at resolution.
    // A clause that the trigger itself holds would need an observer.
    let clause = intervening
        .map(|condition| {
            super::trigger::intervening(lowering, condition, Some(&mut trigger))?
                .ok_or_else(|| refuse(lowering, operation, "reflexive intervening condition"))
        })
        .transpose()?;
    check_child(lowering, operation, &child)?;
    // Both would give their granted abilities the ordinals of one line.
    if !child.continuous_grants.is_empty() && !scope.continuous_grants.is_empty() {
        return Err(refuse(lowering, operation, "grants of both abilities"));
    }
    let (mut numbers, counts, reads_object, dealer) = lifted
        .map(|lifting| {
            let reads_object = lifting.reads_object();
            (
                lifting.numbers,
                lifting.counts,
                reads_object,
                lifting.dealer,
            )
        })
        .unwrap_or_default();
    for number in &mut numbers {
        if let Lifted::Count(place) = *number {
            let count = counts
                .get(place)
                .ok_or_else(|| refuse(lowering, operation, "value of the first ability"))?;
            *number = Lifted::Computed(super::values::lower_int(lowering, scope, count)?);
        }
    }
    // Each read has its own parameter and capture. Another number parameter,
    // or one from a discarded attempt, would take the wrong value.
    let parameters = child
        .program
        .parameters
        .iter()
        .filter(|parameter| parameter.value_type == ValueType::Int)
        .count();
    if !numbers.is_empty()
        && (parameters != numbers.len()
            || numbers.len() > usize::from(vizier_rules::REFLEXIVE_VALUE_CAPTURES))
    {
        return Err(refuse(lowering, operation, "value of the first ability"));
    }
    paid_mode_count(
        lowering,
        scope,
        operation,
        &child,
        (named, reads_object),
        &mut numbers,
    )?;
    let mut child = child;
    if reads_object {
        object_first(lowering, operation, &mut child)?;
    }
    let reads = reads_object
        || numbers
            .iter()
            .any(|number| matches!(number, Lifted::Object(_)));
    // The creator captures the X that the child read.
    let x = if numbers.iter().any(|number| matches!(number, Lifted::X)) {
        let Some(x) = scope.announced_x() else {
            return Err(refuse(lowering, operation, "value of the first ability"));
        };
        Some(x)
    } else {
        None
    };
    let performed = if tokens.is_some() {
        None
    } else {
        performance(lowering, scope, operation, (test, given), reads)?
    };
    let (happened, object) = performed.map_or((None, None), |performed| {
        (performed.happened, performed.object)
    });
    let object = object.or_else(|| {
        let army = amassed.filter(|_| reads)?;
        scope.selections.get(&army).map(|&(army, _)| army)
    });
    if reads && object.is_none() && tokens.is_none() && !dealer {
        return Err(refuse(lowering, operation, "value of the first ability"));
    }
    let event = if tokens.is_some() && reads_object {
        None
    } else {
        event_object(
            lowering,
            scope,
            operation,
            &child,
            (object, dealer, reads_object),
        )?
    };
    // And the player of its event, as a target that the trigger keeps.
    let player = if child.event_player.is_some() {
        let player = players::lower_player(lowering, scope, &ir::PlayerRef::EventSubject)?;
        Some(objects::as_target(scope, player))
    } else {
        None
    };
    // A creation for each player, and a further one, make the same ability.
    // Each must be free of values that only one of them has.
    let plain = tokens.is_none()
        && (object, x, event, player) == (None, None, None, None)
        && numbers.is_empty();
    if scope.loop_player.is_some() && !plain {
        return Err(refuse(
            lowering,
            operation,
            "reflexive trigger for each player",
        ));
    }
    if scope.scheduled.is_some() && !plain {
        return Err(refuse(lowering, operation, "second created ability"));
    }
    scope.keyword_actions.extend(child.keyword_actions.clone());
    let part = group::part(
        NodeAbility::Triggered(Box::new(NodeTriggered {
            condition: clause,
            trigger,
            body: child,
            zones: None,
        })),
        group::PartRole::CreatedWatch(vizier_content_magic::REFLEXIVE_LINK_ROLE),
    );
    // "Whenever a card is drawn this way" triggers once for each such event
    // (rule 603.12a), and one definition serves all of them. The creation
    // names no second payload.
    if group::share(&mut scope.scheduled, part) != Ok(false) {
        return Err(refuse(lowering, operation, "second created ability"));
    }
    if scope.mana_productions != 0 {
        // No instruction creates it, so nothing of the ability can reach it.
        let bare = plain && test.is_none() && given.is_none() && of_event.is_none();
        if !bare || intervening.is_some() {
            return Err(refuse(
                lowering,
                operation,
                "reflexive trigger in a mana ability",
            ));
        }
        return Ok(());
    }
    if let Some(tokens) = tokens {
        return token_receipt::each(scope, tokens, |scope, token| {
            let event = if reads_object { Some(token) } else { event };
            let captured = (Some(token), x, event, player);
            guarded(lowering, scope, intervening, captured, &numbers)
        });
    }
    if let Some(happened) = happened {
        scope.emitter.open_block();
        guarded(
            lowering,
            scope,
            intervening,
            (object, x, event, player),
            &numbers,
        )?;
        let operations = scope.emitter.close_block();
        scope
            .emitter
            .push(flow::conditional(happened, false, operations, Vec::new()));
        return Ok(());
    }
    // What the text says of the damage is tested as it is prevented, and no
    // more as the ability resolves.
    let parts = of_event.map_or(&[][..], |condition| {
        if let ir::Condition::AllOf(parts) = condition {
            parts.as_slice()
        } else {
            std::slice::from_ref(condition)
        }
    });
    let tests = parts
        .iter()
        .map(|part| flow::lower_condition(lowering, scope, part))
        .gather::<Lowered<Vec<_>>>()?;
    for _ in &tests {
        scope.emitter.open_block();
    }
    guarded(
        lowering,
        scope,
        intervening,
        (object, x, event, player),
        &numbers,
    )?;
    for holds in tests.into_iter().rev() {
        let operations = scope.emitter.close_block();
        scope
            .emitter
            .push(flow::conditional(holds, false, operations, Vec::new()));
    }
    Ok(())
}

/// Only a value bound to this reveal can cross into its child. A reveal
/// has no transition object and supplies no announced X of its own.
fn readable(
    scope: &Scope,
    test: Option<(u32, receipt::Test<'_>)>,
    given: Option<Given>,
) -> Lifting {
    let performed = match test {
        Some((result, receipt::Test::Performed(_))) => Some(result),
        Some((_, receipt::Test::Revealed(_))) | None => None,
    };
    let paid = scope
        .paid_amounts
        .iter()
        .map(|(&result, &amount)| (result, amount))
        .gather::<Vec<_>>();
    let rolled = scope.die_rolls.results().gather::<Vec<_>>();
    let excess = match given {
        Some(Given::Excess(excess)) => Some(excess),
        Some(Given::Set(_)) | None => None,
    };
    let mut lifting = Lifting::new(performed, scope.offered_x, paid)
        .with_rolls(rolled)
        .with_excess(excess)
        .with_amount(scope.damage_amount);
    lifting.repeated_mana = scope.repeated_mana.filter(|(id, _)| Some(*id) == performed);
    if let Some((_, receipt::Test::Revealed(set))) = test {
        lifting.revealed = scope
            .bound_numbers
            .iter()
            .filter(|number| number.revealed == Some(set))
            .map(|number| (number.result, number.value))
            .gather::<Vec<_>>();
    }
    lifting
}

/// The bodies that no queued reflexive trigger can run.
fn check_child(
    lowering: &mut Lowering,
    operation: &ir::Operation,
    child: &NodeBody,
) -> Lowered<()> {
    let slot = if child.payment.is_some()
        || child
            .scheduled
            .as_ref()
            .is_some_and(|part| !part.can_nest())
    {
        "staged reflexive trigger"
    } else if child.cast_spell.is_some() {
        "cast in a reflexive trigger"
    } else if vizier_content_magic::granting_object::parameter(&child.program).is_some() {
        // The engine captures a grantor only as an ordinary event triggers.
        "grantor in a reflexive trigger"
    } else {
        return Ok(());
    };
    Err(refuse(lowering, operation, slot))
}

/// Put the one object parameter of the child before its targets: the captures
/// of a trigger precede the announced targets in the input list.
fn object_first(
    lowering: &mut Lowering,
    operation: &ir::Operation,
    child: &mut NodeBody,
) -> Lowered<()> {
    if child.observed_permanent == Some(ObservedPermanent::Inherited)
        || child.event_player.is_some()
    {
        return Err(refuse(
            lowering,
            operation,
            "object of the first ability beside an event capture",
        ));
    }
    let object_params = child
        .program
        .parameters
        .iter()
        .filter(|parameter| parameter.value_type == ValueType::Object)
        .count();
    if object_params != 1 {
        return Err(refuse(
            lowering,
            operation,
            "object of the first ability beside another object parameter",
        ));
    }
    if let Some(index) = child
        .program
        .parameters
        .iter()
        .position(|parameter| parameter.value_type == ValueType::Object)
    {
        let param = child.program.parameters.remove(index);
        child.program.parameters.insert(0, param);
    }
    Ok(())
}

/// The object of its event or receipt that the creator captures, because the
/// child read it.
fn event_object(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    child: &NodeBody,
    (object, dealer, reads_object): (Option<Register>, bool, bool),
) -> Lowered<Option<Register>> {
    if dealer {
        return Ok(Some(*scope.dealer.get_or_insert_with(|| {
            scope.emitter.parameter(ValueType::Object)
        })));
    }
    if reads_object {
        let set =
            object.ok_or_else(|| refuse(lowering, operation, "value of the first ability"))?;
        return Ok(Some(object_refs::sole(scope, set)));
    }
    if child.observed_permanent == Some(ObservedPermanent::Inherited) {
        let subject = object_refs::known(lowering, scope, &ir::ObjectRef::EventSubject)?;
        return Ok(Some(object_refs::object_of(scope, subject)));
    }
    Ok(None)
}

/// What the first ability acted on, its X, and the object and the player of
/// its event.
type Captured = (
    Option<Register>,
    Option<Register>,
    Option<Register>,
    Option<Register>,
);

/// Create the trigger, only while its intervening "if" is true.
fn guarded(
    lowering: &mut Lowering,
    scope: &mut Scope,
    intervening: Option<&ir::Condition>,
    captured: Captured,
    numbers: &[Lifted],
) -> Lowered<()> {
    let Some(condition) = intervening else {
        create(scope, captured, numbers);
        return Ok(());
    };
    let holds = flow::lower_condition(lowering, scope, condition)?;
    scope.emitter.open_block();
    create(scope, captured, numbers);
    let operations = scope.emitter.close_block();
    scope
        .emitter
        .push(flow::conditional(holds, false, operations, Vec::new()));
    Ok(())
}

/// Whether an activated ability without a target added mana. If it is a mana
/// ability, it resolves as it is activated (rule 605.3b), so the engine
/// observes the activation for the reflexive trigger. The frame refuses every
/// other ability.
fn of_activation(scope: &Scope) -> bool {
    scope.mana_productions == 1
        && scope.resolution == Resolution::Activated
        && scope.emitter.depth() == 0
        && !scope.bindings.announces()
        && !(scope.spell_mode || scope.triggered_mode)
}

/// The ability has one controller when it creates the trigger.
fn check_creator(
    lowering: &mut Lowering,
    scope: &Scope,
    operation: &ir::Operation,
    several: bool,
) -> Lowered<()> {
    // A mode hands its child to the whole modal ability.
    let mode = scope.spell_mode || scope.triggered_mode;
    let resolves = matches!(
        scope.resolution,
        Resolution::Spell | Resolution::Activated | Resolution::Triggered
    );
    let slot = if !resolves && !mode {
        "reflexive trigger of this resolution"
    } else if scope.mana_productions != 0 && !of_activation(scope) {
        "reflexive trigger in a mana ability"
    } else if scope.acting_player.is_some() {
        "reflexive trigger for each player"
    } else if !several && scope.bindings.announces() && scope.bindings.single_target().is_none() {
        // One illegal target among several stops a delayed creation.
        "reflexive trigger beside several targets"
    } else {
        return Ok(());
    };
    Err(refuse(lowering, operation, slot))
}

/// The registration the engine turns into a queued trigger. Its duration is
/// never read. `object` and `x` hold the `numbers` that the child reads, and
/// `event` and `player` are those of the creator's event.
fn create(scope: &mut Scope, (object, x, event, player): Captured, numbers: &[Lifted]) {
    receipt_value::capture(scope, object, x, numbers);
    if let Some(player) = player {
        let tag = vizier_rules::REFLEXIVE_PLAYER_CAPTURE;
        scope.emitter.capture(CaptureSpec {
            tag,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        });
        scope.emitter.push(Operation::Capture {
            capture_tag: tag,
            value: player,
        });
    }
    if let Some(event) = event {
        let tag = vizier_rules::REFLEXIVE_OBJECT_CAPTURE;
        scope.emitter.capture(CaptureSpec {
            tag,
            kind: CaptureKind::LastKnownReference,
            value_type: ValueType::Object,
        });
        scope.emitter.push(Operation::Capture {
            capture_tag: tag,
            value: event,
        });
    }
    let controller = scope.controller();
    let subject = objects::as_target(scope, controller);
    let ability = scope.ability();
    let length = scope.emitter.register(ValueType::Duration);
    scope.emitter.push(Operation::ConstDuration {
        out: length,
        value: DurationKind::UntilEndOfTurn,
    });
    scope.emitter.require(Capability::CoreAction(
        ActionKind::CreateDelayedTriggeredAbility,
    ));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::CreateDelayedTriggeredAbility,
        inputs: vec![ability, subject, length],
        continuation_slot: None,
        item_bound: 1,
    });
}

fn refuse(
    lowering: &mut Lowering,
    operation: &ir::Operation,
    gap: &'static str,
) -> super::context::Refused {
    lowering.refuse("Operation", operation, NodeCapability::Engine(gap))
}
