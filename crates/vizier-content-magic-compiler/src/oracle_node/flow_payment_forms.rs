//! The payments that the engine decodes as one canonical shape: a counter
//! that its target's controller can pay to prevent, and "discard a card. If
//! you do, draw".

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, DecisionKind, IntegerComparison, MAXIMUM_BOUNDED_ITEMS, Operation,
    ProposalKind, QueryKind, Register, SelectorKind, ValueType,
};

use super::super::{
    context::{Lowered, Lowering, NodeCapability},
    object_refs, objects, values,
};
use super::{Payment, Resolution, Scope};

/// The action accepts fixed generic mana, the frame's announced X, its
/// existing encoded colored-or-generic alternative, or generic mana that the
/// program counts as it resolves.
#[derive(Clone, Copy)]
pub(super) enum CounterAmount {
    Fixed(i64),
    ChosenX,
    TargetToughness,
    Counted,
}

pub(super) fn counter_unless_pays(pair: &Payment<'_>) -> Option<(CounterAmount, bool)> {
    let ir::PlayerRef::ControllerOf(payer) = pair.player else {
        return None;
    };
    // The engine's existing target payment action also encodes life equal
    // to that target's current toughness and destruction without regeneration.
    if pair.optional
        && pair.negated
        && pair.otherwise.instructions.is_empty()
        && matches!(
            payer.as_ref(),
            ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }
        )
        && let [
            ir::CostPart::Life(ir::Expr::ObjectProperty {
                object,
                property: ir::Property::Toughness,
                information: ir::Information::CurrentOrLastKnown,
            }),
        ] = pair.cost.parts.as_slice()
        && object_refs::same(payer, object)
        && let [
            ir::Instruction::Effect {
                operation:
                    ir::Operation::Destroy {
                        objects: ir::ObjectSet::One(destroyed),
                        regeneration: false,
                    },
                ..
            },
        ] = pair.then.instructions.as_slice()
        && object_refs::same(payer, destroyed)
    {
        return Some((CounterAmount::TargetToughness, false));
    }
    let amount = match pair.cost.parts.as_slice() {
        [ir::CostPart::Mana(symbols)] => match symbols.as_slice() {
            [ir::ManaSymbol::Generic(amount)] => CounterAmount::Fixed(i64::from(*amount)),
            [ir::ManaSymbol::X] => CounterAmount::ChosenX,
            _ => return None,
        },
        [ir::CostPart::Choice(choices)] => {
            let [colored, generic] = choices.as_slice() else {
                return None;
            };
            let ([ir::CostPart::Mana(colored)], [ir::CostPart::Mana(generic)]) =
                (colored.parts.as_slice(), generic.parts.as_slice())
            else {
                return None;
            };
            let ([ir::ManaSymbol::Color(color)], [ir::ManaSymbol::Generic(generic)]) =
                (colored.as_slice(), generic.as_slice())
            else {
                return None;
            };
            let color = super::super::vocabulary::fixed_color(color)?;
            CounterAmount::Fixed(crate::CounterPaymentSpec::encode_mana_alternatives(
                color,
                i64::from(*generic),
            )?)
        }
        parts if !parts.is_empty() && parts.iter().all(|part| counted_term(part).is_some()) => {
            CounterAmount::Counted
        }
        _ => return None,
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Counter {
                    objects: ir::ObjectSet::One(countered),
                    destination: ir::MovementDestination::OwnersGraveyard(arrival),
                    destination_when: None,
                },
            ..
        },
        consequences @ ..,
    ] = pair.then.instructions.as_slice()
    else {
        return None;
    };
    if !pair.optional
        || !pair.negated
        || !pair.otherwise.instructions.is_empty()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !matches!(payer.as_ref(), ir::ObjectRef::Target { index: 0, .. })
        || !object_refs::same(payer, countered)
    {
        return None;
    }
    let unpaid_mana = !consequences.is_empty();
    if unpaid_mana
        && (!matches!(amount, CounterAmount::ChosenX)
            || !unpaid_mana_consequences(consequences, payer))
    {
        return None;
    }
    Some((amount, unpaid_mana))
}

/// "Counter it unless that player pays {N}" after a cast. The payment names
/// the controller of the cast spell, the player who cast it (rule 112.2), so
/// the program reads the spell and no player, as ward does (rule 702.21a).
pub(super) fn counters_the_cast_spell(pair: &Payment<'_>) -> bool {
    pair.negated
        && pair.otherwise.instructions.is_empty()
        && matches!(pair.cost.parts.as_slice(), [ir::CostPart::Mana(_)])
        && matches!(
            pair.then.instructions.as_slice(),
            [ir::Instruction::Effect {
                operation: ir::Operation::Counter {
                    objects: ir::ObjectSet::One(ir::ObjectRef::EventSubject),
                    destination: ir::MovementDestination::OwnersGraveyard(arrival),
                    destination_when: None,
                },
                ..
            }] if arrival.counters.is_empty() && arrival.states.is_empty()
        )
}

/// The counter action of the payment "unless its controller pays": the target,
/// the amount and the two unpaid consequences.
pub(super) fn emit_counter_payment(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
    amount: CounterAmount,
    unpaid_mana: bool,
) -> Lowered<()> {
    let object = lowering.field("player", |lowering| {
        // The payer is the countered spell's controller; the action
        // reads the target and names its controller itself.
        let ir::PlayerRef::ControllerOf(object) = pair.player else {
            return Err(lowering.refuse("PlayerRef", pair.player, NodeCapability::Slot("payer")));
        };
        objects::lower_object(lowering, scope, object)
    })?;
    let amount = match amount {
        CounterAmount::Fixed(amount) => scope.emitter.constant(amount),
        CounterAmount::ChosenX => scope.announced_x().ok_or_else(|| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("an X that this program does not hold"),
            )
        })?,
        CounterAmount::TargetToughness => scope
            .emitter
            .constant(crate::CounterPaymentSpec::TARGET_TOUGHNESS_SENTINEL),
        CounterAmount::Counted => lowering.field("cost", |lowering| {
            counted_amount(lowering, scope, operation, pair.cost)
        })?,
    };
    let flags = [(), ()].map(|()| {
        let flag = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::ConstBool {
            out: flag,
            value: unpaid_mana,
        });
        flag
    });
    super::super::operation::apply(
        scope,
        ActionKind::CounterTargetUnlessControllerPays,
        vec![object, amount, flags[0], flags[1]],
        1,
    );
    Ok(())
}

/// The fixed generic mana of one cost part, and the generic mana it adds for
/// each unit of a number read on resolution. `None` for any other part.
fn counted_term(part: &ir::CostPart) -> Option<(i64, Option<(i64, &ir::Expr)>)> {
    if let ir::CostPart::Mana(symbols) = part {
        let (generic, x) = generic_and_x(symbols)?;
        return (x == 0).then_some((generic, None));
    }
    if let ir::CostPart::ManaWithX {
        mana,
        x: Some(value),
    } = part
    {
        let (generic, x) = generic_and_x(mana)?;
        return Some((generic, (x > 0).then_some((x, value))));
    }
    if let ir::CostPart::Repeated { part, times } = part
        && let ir::CostPart::Mana(symbols) = part.as_ref()
    {
        let (generic, x) = generic_and_x(symbols)?;
        return (x == 0).then_some((0, Some((generic, times))));
    }
    None
}

/// The generic mana and the number of {X} of a cost without other symbols.
fn generic_and_x(symbols: &[ir::ManaSymbol]) -> Option<(i64, i64)> {
    symbols
        .iter()
        .try_fold((0, 0), |(generic, x), symbol| match symbol {
            ir::ManaSymbol::Generic(amount) => Some((generic + i64::from(*amount), x)),
            ir::ManaSymbol::X => Some((generic, x + 1)),
            ir::ManaSymbol::Color(_)
            | ir::ManaSymbol::Snow
            | ir::ManaSymbol::Hybrid(..)
            | ir::ManaSymbol::Phyrexian(_)
            | ir::ManaSymbol::MonocoloredHybrid(_)
            | ir::ManaSymbol::Rainbow => None,
        })
}

/// The generic mana the payer is asked for, read on resolution before the
/// payment is offered (rules 118.12 and 608.2h). A number below zero counts
/// as zero (rule 107.1b). One term for each cost part.
fn counted_amount(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    cost: &ir::Cost,
) -> Lowered<Register> {
    let mut fixed = 0;
    let mut total = None;
    for part in &cost.parts {
        let Some((generic, counted)) = counted_term(part) else {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Slot("counted payment amount"),
            ));
        };
        fixed += generic;
        let Some((factor, count)) = counted else {
            continue;
        };
        let term = scaled(lowering, scope, factor, count)?;
        total = Some(total.map_or(term, |sum| add(scope, sum, term)));
    }
    Ok(match total {
        None => scope.emitter.constant(fixed),
        Some(sum) if fixed == 0 => sum,
        Some(sum) => {
            let fixed = scope.emitter.constant(fixed);
            add(scope, sum, fixed)
        }
    })
}

/// `factor` for each unit of `count`. A number below zero counts as zero
/// (rule 107.1b). Every payment that repeats mana computes its amount here.
pub(super) fn scaled(
    lowering: &mut Lowering,
    scope: &mut Scope,
    factor: i64,
    count: &ir::Expr,
) -> Lowered<Register> {
    let term = values::nonnegative(lowering, scope, count)?;
    if factor == 1 {
        return Ok(term);
    }
    let factor = scope.emitter.constant(factor);
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedMultiply {
        out,
        left: term,
        right: factor,
    });
    Ok(out)
}

fn add(scope: &mut Scope, left: Register, right: Register) -> Register {
    let out = scope.emitter.register(ValueType::Int);
    scope
        .emitter
        .push(Operation::CheckedAdd { out, left, right });
    out
}

/// "Any player pays": each player in turn order from the active player is
/// offered the payment until one pays (rules 101.4 and 118.12a). The engine
/// makes that offer for an ability and starts it with a captured player if the
/// ability has one, so only an activated ability, which captures none, lowers.
pub(super) fn any_player(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
) -> Option<Lowered<()>> {
    if !matches!(pair.player, ir::PlayerRef::FirstWilling(players)
        if matches!(players.as_ref(), ir::PlayerSet::All))
        || scope.resolution != Resolution::Activated
        || scope.payment.is_some()
        || !pair.otherwise.instructions.is_empty()
        || pair.then.instructions.is_empty()
    {
        return None;
    }
    let [ir::CostPart::Mana(symbols)] = pair.cost.parts.as_slice() else {
        return None;
    };
    Some(offer_any_player(lowering, scope, operation, pair, symbols))
}

fn offer_any_player(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
    symbols: &[ir::ManaSymbol],
) -> Lowered<()> {
    let cost = super::payment::fixed_mana(lowering, operation, symbols)?;
    super::payment_effect(lowering, scope, operation, pair.then, false, false)?;
    scope.payment = Some(crate::ResolutionPaymentSpec {
        cost: crate::ResolutionPaymentCostSpec::Fixed(cost),
        payer: crate::TriggerPlayer::AnyPlayer,
        effect_on: if pair.negated {
            crate::ResolutionPaymentOutcome::Declined
        } else {
            crate::ResolutionPaymentOutcome::Paid
        },
        repetition: vizier_content_magic::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    Ok(())
}

/// Both consequences name the same controller as the payment. The action
/// implements this combined unpaid policy, not arbitrary conditional effects.
fn unpaid_mana_consequences(consequences: &[ir::Instruction], payer: &ir::ObjectRef) -> bool {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::SetTapped {
                    objects:
                        ir::ObjectSet::Zone {
                            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                            kind: ir::ObjectKind::Permanent,
                            filter: ir::ObjectFilter::AllOf(filters),
                        },
                    tapped: true,
                },
            ..
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::Keyword {
                    actor: ir::PlayerSet::One(ir::PlayerRef::ControllerOf(actor)),
                    action: ir::KeywordAction::LoseUnspentMana,
                },
            ..
        },
    ] = consequences
    else {
        return false;
    };
    object_refs::same(payer, actor)
        && matches!(filters.as_slice(),
        [ir::ObjectFilter::CardType(CardType::Land),
         ir::ObjectFilter::HasActivatedAbility(ir::ActivationFilter::Mana),
         ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::ControllerOf(controller)))]
        if object_refs::same(payer, controller))
}

/// How many cards the controller draws in "discard a card. If you do, draw
/// N cards": a payment of one discarded card of any kind, and a draw of a
/// constant count when it was made.
pub(super) fn discard_then_draw(pair: &Payment<'_>) -> Option<u16> {
    let [
        ir::CostPart::Discard {
            count: ir::Expr::Constant(1),
            filter: ir::ObjectFilter::Any,
            random: false,
        },
    ] = pair.cost.parts.as_slice()
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Draw {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    amount: ir::Expr::Constant(count),
                },
            ..
        },
    ] = pair.then.instructions.as_slice()
    else {
        return None;
    };
    (matches!(pair.player, ir::PlayerRef::AbilityController)
        && !pair.negated
        && pair.otherwise.instructions.is_empty())
    .then(|| u16::try_from(*count).ok())
    .flatten()
}

/// The operations of a conditional discard and draw (rules 701.9 and
/// 118.12): the controller's hand-size guard, for an optional payment the
/// controller's answer, then the chosen discard and the draw. The engine
/// decodes and resumes this exact shape, including registers, continuation
/// slots and order.
pub(super) fn emit_discard_then_draw(scope: &mut Scope, count: u16, optional: bool) {
    let player = scope.controller();
    let emitter = &mut scope.emitter;
    let size = emitter.register(ValueType::Int);
    let zero = emitter.register(ValueType::Int);
    let has_card = emitter.register(ValueType::Bool);
    let draw = emitter.register(ValueType::Int);
    for capability in [
        Capability::CandidateSelection,
        Capability::StateQuery,
        Capability::PlayerDecision,
        Capability::DrawProposal,
    ] {
        emitter.require(capability);
    }
    emitter.push(Operation::Query {
        out: size,
        kind: QueryKind::PlayerHandSize,
        inputs: vec![player],
    });
    emitter.push(Operation::ConstInt {
        out: zero,
        value: 0,
    });
    emitter.push(Operation::CompareInt {
        out: has_card,
        left: size,
        right: zero,
        comparison: IntegerComparison::GreaterThan,
    });
    let answer = optional.then(|| {
        (
            emitter.register(ValueType::DecisionOptionSet),
            emitter.register(ValueType::Bool),
        )
    });
    emitter.open_block();
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::DiscardChosen));
    let discard_slot = scope.emitter.continuation();
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::DiscardChosen,
        inputs: vec![player, player],
        continuation_slot: Some(discard_slot),
        item_bound: MAXIMUM_BOUNDED_ITEMS,
    });
    scope.emitter.push(Operation::ConstInt {
        out: draw,
        value: i64::from(count),
    });
    scope.emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::Draw,
        inputs: vec![player, draw],
    });
    let mut accepted = scope.emitter.close_block();
    if let Some((options, choice)) = answer {
        let slot = scope.emitter.continuation();
        accepted = vec![
            Operation::Select {
                out: options,
                selector: SelectorKind::BooleanOptions,
                inputs: Vec::new(),
                maximum: 2,
            },
            Operation::Choose {
                out: choice,
                player,
                options,
                kind: DecisionKind::Boolean,
                continuation_slot: slot,
                maximum: 1,
            },
            Operation::If {
                condition: choice,
                then_operations: accepted,
                else_operations: Vec::new(),
            },
        ];
    }
    scope.emitter.push(Operation::If {
        condition: has_card,
        then_operations: accepted,
        else_operations: Vec::new(),
    });
}
