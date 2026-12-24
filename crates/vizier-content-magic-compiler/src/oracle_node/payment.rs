//! Typed operands for a fixed resolution mana payment.

use oracle_ir_grammar::model::ir;
use vizier_rules::ProgramAction;

use super::super::context::{Lowered, Lowering, NodeCapability};

/// A choice of any number of counters on the original source. The receipt
/// identifies the paid component, independently of its eventual consumer.
pub(super) fn source_counter_choice(cost: &ir::Cost) -> Option<crate::CounterKind> {
    let [ir::CostPart::RemoveCounters { removals }] = cost.parts.as_slice() else {
        return None;
    };
    let [
        ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            kind: Some(kind),
            amount: ir::CounterAmount::Count(ir::Count::AnyNumber),
            selection: None,
        },
    ] = removals.as_slice()
    else {
        return None;
    };
    super::super::vocabulary::resolved_counter(kind)
}

/// Bind an optional tap-state payment separately from its receipt consumer.
pub(super) fn optional_untap(
    lowering: &mut Lowering,
    scope: &mut super::Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    use super::{Extent, Resolution, body};
    if scope.untap_payment_branch {
        return None;
    }
    if let Some((receipt, target)) = scope.untap_payment.take() {
        let ir::Instruction::If {
            condition,
            then,
            otherwise,
        } = instruction
        else {
            return Some(Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("untap payment receipt"),
            )));
        };
        if !scope.final_step
            || !matches!(condition, ir::Condition::PaymentChosen(id) if id.0 == receipt)
            || !otherwise.instructions.is_empty()
            || then.instructions.len() != 1
        {
            return Some(Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("untap payment receipt"),
            )));
        }
        scope.untap_payment = Some((receipt, target));
        scope.untap_payment_branch = true;
        let extent = std::mem::replace(&mut scope.extent, Extent::Whole);
        let lowered = body::lower_program(lowering, scope, then);
        scope.extent = extent;
        scope.untap_payment_branch = false;
        // The branch consumes the payment fact, so the nested body cannot
        // publish it or run another payment under this decision.
        if let Err(error) = lowered {
            return Some(Err(error));
        }
        if !scope.untap_payment_complete {
            return Some(Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("untap payment continuation"),
            )));
        }
        scope.optional_resolution = true;
        return Some(Ok(()));
    }
    let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::PayCost {
                player: ir::PlayerRef::AbilityController,
                optional: true,
                cost,
            },
    } = instruction
    else {
        return None;
    };
    let [
        ir::CostPart::ChangeTapState {
            selections,
            symbol: false,
            tapped: false,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [selection] = selections.as_slice() else {
        return None;
    };
    let ir::ObjectSet::One(ir::ObjectRef::Target { slot, index }) = &selection.objects else {
        return None;
    };
    if selection.choose.is_some()
        || scope.resolution != Resolution::Triggered
        || scope.extent != Extent::Whole
        || !scope.emitter.body_is_empty()
        || !scope.bindings.single_permanent_target()
        || scope.optional_resolution
        || scope.payment.is_some()
        || !scope.bindings.has_source()
    {
        return None;
    }
    let target = scope.bindings.target(slot.0, *index)?;
    scope.controller();
    scope.untap_payment = Some((result.0, target.register));
    Some(Ok(()))
}

/// Bind a target controller's optional mana-value payment and its receipt.
/// The target predicate proves that controller is the active player at resolution.
pub(super) fn target_mana_value(
    lowering: &mut Lowering,
    scope: &mut super::Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    use super::{Extent, Resolution, body};
    if let Some((receipt, 0)) = scope.target_mana_payment {
        let ir::Instruction::If {
            condition,
            then,
            otherwise,
        } = instruction
        else {
            return Some(Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("target payment receipt"),
            )));
        };
        if !scope.final_step
            || super::tests_payment(condition, &ir::ResultId(receipt)) != Some(true)
            || !otherwise.instructions.is_empty()
        {
            return Some(Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("target payment receipt"),
            )));
        }
        scope.target_mana_payment = Some((receipt, 1));
        let previous = std::mem::replace(&mut scope.extent, Extent::Whole);
        let result = body::lower_program(lowering, scope, then);
        scope.extent = previous;
        if let Err(error) = result {
            return Some(Err(error));
        }
        if scope.target_mana_payment != Some((receipt, 3)) {
            return Some(Err(lowering.refuse(
                "Program",
                then,
                NodeCapability::Binding("target payment continuation"),
            )));
        }
        scope.target_mana_payment = None;
        scope.target_mana_payment_complete = true;
        scope.payment = Some(crate::ResolutionPaymentSpec {
            cost: crate::ResolutionPaymentCostSpec::DynamicGeneric(
                crate::ResolutionNumberExpression::ObjectManaValue { object_index: 0 },
            ),
            payer: crate::TriggerPlayer::ActivePlayer,
            effect_on: crate::ResolutionPaymentOutcome::Declined,
            repetition: crate::ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: Vec::new(),
        });
        return Some(Ok(()));
    }
    if let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::PayCost {
                player: ir::PlayerRef::ControllerOf(object),
                cost,
                optional: true,
            },
    } = instruction
        && matches!(
            object.as_ref(),
            ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }
        )
        && let [ir::CostPart::ManaWithX { mana, x: Some(x) }] = cost.parts.as_slice()
        && matches!(mana.as_slice(), [ir::ManaSymbol::X])
        && super::super::continuous::target_mana_value(x)
        && scope.resolution == Resolution::Activated
        && scope.extent == Extent::Whole
        && scope.emitter.body_is_empty()
        && scope.bindings.single_permanent_target()
        && scope.bindings.active_player_target
        && scope.payment.is_none()
    {
        scope.target_mana_payment = Some((result.0, 0));
        return Some(Ok(()));
    }
    None
}

/// Bind a first-willing opponent's fixed payment, then lower the receipt's
/// independent continuation. The deployed activated payment stage runs that
/// continuation only after every opponent declines or cannot pay.
pub(super) fn opponent(
    lowering: &mut Lowering,
    scope: &mut super::Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    use super::{Extent, Resolution, body};
    if let Some((result, cost)) = scope.opponent_payment.take() {
        let ir::Instruction::If {
            condition,
            then,
            otherwise,
        } = instruction
        else {
            return Some(Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("opponent payment receipt"),
            )));
        };
        if !scope.final_step
            || super::tests_payment(condition, &ir::ResultId(result)) != Some(true)
            || !otherwise.instructions.is_empty()
            || then.instructions.len() != 1
        {
            return Some(Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("opponent payment receipt"),
            )));
        }
        let previous = std::mem::replace(&mut scope.extent, Extent::Whole);
        let lowered = body::lower_program(lowering, scope, then);
        scope.extent = previous;
        if let Err(error) = lowered {
            return Some(Err(error));
        }
        // The deployed payment stage retains the announced target and then
        // creates a source-bounded captured-controller contribution.
        let program = scope
            .emitter
            .clone()
            .finish(vizier_rules::ProgramKind::Resolution);
        let target = scope.bindings.target(0, 0).map(|target| target.register);
        let control = scope.continuous.first().is_some_and(|contribution| {
            vizier_content_magic::decode_static_operation(contribution)
                == Ok(
                    vizier_content_magic::StaticOperation::SetCapturedController {
                        target_capture: 0,
                        controller_capture: 1,
                    },
                )
        });
        let captures_target = program.operations.iter().any(|operation| {
            matches!(operation, vizier_rules::Operation::Capture { capture_tag: 0, value } if Some(*value) == target)
        });
        let source_duration = program.operations.iter().any(|operation| {
            matches!(operation, vizier_rules::Operation::If { then_operations, .. }
                if then_operations.iter().any(|nested| matches!(nested,
                    vizier_rules::Operation::ConstDuration { value: vizier_rules::DurationKind::WhileSource, .. })))
        });
        if scope.continuous.len() != 1
            || !control
            || !captures_target
            || !source_duration
            || scope.payment.is_some()
            || scope.controller_sacrifice.is_some()
            || scope.optional_resolution
            || scope.object_choice.is_some()
            || program
                .required_capabilities
                .contains(&vizier_rules::Capability::PlayerDecision)
            || vizier_rules::inspect_invocations(&program)
                .actions
                .iter()
                .any(|action| {
                    !matches!(
                        action
                            .kind
                            .invocation_suspension(action.integer_inputs.len()),
                        vizier_rules::ActionSuspension::Never
                    )
                })
        {
            return Some(Err(lowering.refuse(
                "Program",
                then,
                NodeCapability::Engine("opponent payment continuation"),
            )));
        }
        scope.payment = Some(crate::ResolutionPaymentSpec {
            cost: crate::ResolutionPaymentCostSpec::Fixed(cost),
            payer: crate::TriggerPlayer::FirstWillingOpponent,
            effect_on: crate::ResolutionPaymentOutcome::Declined,
            repetition: crate::ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: Vec::new(),
        });
        return Some(Ok(()));
    }
    if let ir::Instruction::Effect {
        result,
        operation:
            operation @ ir::Operation::PayCost {
                player: ir::PlayerRef::FirstWilling(players),
                cost,
                optional: true,
            },
    } = instruction
        && matches!(
            players.as_ref(),
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
        )
        && scope.resolution == Resolution::Activated
        && scope.extent == Extent::Whole
        && scope.emitter.body_is_empty()
        && scope.bindings.single_permanent_target()
        && scope.payment.is_none()
        && let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice()
    {
        return Some(fixed_mana(lowering, operation, symbols).map(|mana| {
            scope.opponent_payment = Some((result.0, mana));
        }));
    }
    None
}

/// A source ante is a conditional zone proposal. The nested executable
/// proposals are evaluated before the source moves by this runtime contract.
pub(super) fn source_ante(
    lowering: &mut Lowering,
    scope: &mut super::Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    use super::{Extent, Resolution};
    use vizier_rules::{Capability, Operation, RegionKind};
    if let Some((receipt, source, ante, _)) = scope.source_ante_payment {
        let ir::Instruction::If {
            condition,
            then,
            otherwise,
        } = instruction
        else {
            return Some(Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("source ante receipt"),
            )));
        };
        if !scope.final_step
            || !matches!(condition, ir::Condition::PaymentChosen(id) if id.0 == receipt)
            || !otherwise.instructions.is_empty()
        {
            return Some(Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("source ante receipt"),
            )));
        }
        scope.emitter.open_block();
        let previous = std::mem::replace(&mut scope.extent, Extent::Branch);
        let lowered = super::body::lower_program(lowering, scope, then);
        scope.extent = previous;
        let operations = scope.emitter.close_block();
        let consumed = scope
            .source_ante_payment
            .take()
            .is_some_and(|(_, _, _, used)| used);
        if let Err(error) = lowered {
            return Some(Err(error));
        }
        // This deployed group plans the cleanup and the draw before committing
        // the source move. Admit only its proposal-only executable contract.
        let controller = scope.controller();
        let valid = matches!(operations.as_slice(), [
            Operation::ResolveRegion { out: inner_ante, kind: RegionKind::Ante, owner: None },
            Operation::Select { out: all, selector: vizier_rules::SelectorKind::ObjectsInRegion, inputs: region, maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS },
            Operation::Select { out: owned, selector: vizier_rules::SelectorKind::ObjectsInSetOwnedByPlayer, inputs: ownership_inputs, maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS },
            Operation::Simultaneous { operations: batch, maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS },
            Operation::ConstInt { out: count, value: 1 },
            Operation::ProposeEvent { kind: vizier_rules::ProposalKind::Draw, inputs: draw },
        ] if region.as_slice() == [*inner_ante] && ownership_inputs.as_slice() == [*all, controller]
            && draw.as_slice() == [controller, *count]
            && matches!(batch.as_slice(), [Operation::ForEach { collection, .. }] if collection == owned));
        if !consumed || !valid {
            return Some(Err(lowering.refuse(
                "Program",
                then,
                NodeCapability::Engine("source ante continuation"),
            )));
        }
        scope.emitter.require(Capability::ZoneMoveProposal);
        scope.emitter.push(Operation::ProposeZoneMoveThen {
            inputs: vec![source, ante, controller],
            operations,
        });
        return Some(Ok(()));
    }
    if let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::PayCost {
                player: ir::PlayerRef::AbilityController,
                cost,
                optional: false,
            },
    } = instruction
        && matches!(
            cost.parts.as_slice(),
            [ir::CostPart::ObjectAction {
                action: ir::CostObjectAction::Ante,
                objects: ir::ObjectSet::One(ir::ObjectRef::Source)
            }]
        )
        && scope.resolution == Resolution::Activated
        && scope.extent == Extent::Whole
        && scope.emitter.body_is_empty()
        && !scope.bindings.announces()
        && let Some(source) = scope.source_information_target()
    {
        let ante = super::super::movement::resolve_region(scope, RegionKind::Ante, None);
        scope.source_ante_payment = Some((result.0, source, ante, false));
        return Some(Ok(()));
    }
    None
}

/// Keep the active player and the observed host across the cost decision.
pub(super) fn step_host(
    lowering: &mut Lowering,
    scope: &mut super::Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    use super::{Extent, Resolution, ValueType, body, branch};
    if let Some((result, cost)) = scope.step_host_payment.take() {
        let ir::Instruction::If {
            condition,
            then,
            otherwise,
        } = instruction
        else {
            return Some(Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("step payment result"),
            )));
        };
        if matches!(condition, ir::Condition::PaymentChosen(id) if id.0 == result)
            && otherwise.instructions.is_empty()
            && matches!(
                then.instructions.as_slice(),
                [ir::Instruction::Effect { .. } | ir::Instruction::Optional { .. }]
            )
        {
            let previous = std::mem::replace(&mut scope.extent, Extent::Whole);
            let lowered = branch(lowering, scope, "then", then);
            scope.extent = previous;
            let operations = match lowered {
                Ok(operations) => operations,
                Err(error) => return Some(Err(error)),
            };
            if then.instructions.is_empty()
                || scope.optional_resolution
                || scope.object_choice.is_some()
                || scope.payment.is_some()
                || scope.controller_sacrifice.is_some()
            {
                return Some(Err(lowering.refuse(
                    "Instruction",
                    instruction,
                    NodeCapability::Engine("a payment inside another payment decision"),
                )));
            }
            for operation in operations {
                scope.emitter.push(operation);
            }
            scope.payment = Some(crate::ResolutionPaymentSpec {
                cost: crate::ResolutionPaymentCostSpec::Fixed(cost),
                payer: crate::TriggerPlayer::ActivePlayer,
                effect_on: crate::ResolutionPaymentOutcome::Paid,
                repetition: crate::ResolutionPaymentRepetition::Once,
                preparation_effects: Vec::new(),
                alternate_effects: Vec::new(),
            });
            return Some(Ok(()));
        }
        if !matches!(condition, ir::Condition::Not(inner) if matches!(inner.as_ref(), ir::Condition::PaymentChosen(id) if id.0 == result))
            || !otherwise.instructions.is_empty()
        {
            return Some(Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("step payment result"),
            )));
        }
        scope.event_subject = Some(scope.emitter.parameter(ValueType::Target));
        let player = scope.emitter.parameter(ValueType::Player);
        scope.event_player = super::super::bindings::EventPlayer::Read(player);
        scope.step_host_payment_branch = true;
        let previous = std::mem::replace(&mut scope.extent, Extent::Whole);
        let lowered = body::lower_program(lowering, scope, then);
        scope.extent = previous;
        scope.step_host_payment_branch = false;
        if let Err(error) = lowered {
            return Some(Err(error));
        }
        let program = scope
            .emitter
            .clone()
            .finish(vizier_rules::ProgramKind::TriggerResolution);
        if !step_host_damage_and_tap(&program) {
            return Some(Err(lowering.refuse(
                "Program",
                then,
                NodeCapability::Engine("step payment continuation"),
            )));
        }
        scope.payment = Some(crate::ResolutionPaymentSpec {
            cost: crate::ResolutionPaymentCostSpec::Fixed(cost),
            payer: crate::TriggerPlayer::ActivePlayer,
            effect_on: crate::ResolutionPaymentOutcome::Declined,
            repetition: crate::ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: Vec::new(),
        });
        return Some(Ok(()));
    }
    if let ir::Instruction::Effect {
        result,
        operation:
            operation @ ir::Operation::PayCost {
                player: ir::PlayerRef::EventSubject,
                cost,
                optional: true,
            },
    } = instruction
        && scope.resolution == Resolution::Triggered
        && scope.extent == Extent::Whole
        && scope.observed_permanent
            == Some(super::super::event_subject::ObservedPermanent::StepHost)
        && scope.event_player == super::super::bindings::EventPlayer::TurnPlayer
        && scope.emitter.body_is_empty()
        && scope.payment.is_none()
        && let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice()
    {
        let cost = match fixed_mana(lowering, operation, symbols) {
            Ok(cost) => cost,
            Err(error) => return Some(Err(error)),
        };
        scope.step_host_payment = Some((result.0, cost));
        return Some(Ok(()));
    }
    None
}

/// Only the conditional that tests the tap receipt may read its mana value.
pub(super) fn tap_for_mana(
    lowering: &mut Lowering,
    scope: &mut super::Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    if let Some(payment) = scope.tap_mana_payment
        && !payment.in_branch
    {
        let valid = if let ir::Instruction::If {
            condition,
            then,
            otherwise,
        } = instruction
        {
            if matches!(condition, ir::Condition::PaymentChosen(id) if id.0 == payment.result)
                && otherwise.instructions.is_empty()
                && then.instructions.len() == 1
            {
                scope.tap_mana_payment.as_mut().expect("payment").in_branch = true;
                let lowered = super::super::body::lower_program(lowering, scope, then);
                lowered.is_ok() && scope.tap_mana_payment.is_none()
            } else {
                false
            }
        } else {
            false
        };
        if valid {
            return Some(Ok(()));
        }
        scope.tap_mana_payment = None;
        return Some(Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("tap payment branch"),
        )));
    }
    if let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::PayCost {
                player,
                cost,
                optional,
            },
    } = instruction
        && let Some(target) = tap_target_cost(scope, player, cost, *optional)
    {
        scope.tap_mana_payment = Some(super::super::bindings::TapManaPayment {
            result: result.0,
            target,
            in_branch: false,
        });
        return Some(Ok(()));
    }
    None
}

/// Executable input accepted by the attached-step payment continuation.
pub(in super::super) fn step_host_damage_and_tap(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{ActionKind, Operation, ProposalKind, ValueType};
    let [host, player] = program.parameters.as_slice() else {
        return false;
    };
    if host.value_type != ValueType::Target
        || player.value_type != ValueType::Player
        || !program.captures.is_empty()
    {
        return false;
    }
    matches!(program.operations.as_slice(), [
        Operation::ConstInt { out: amount, value: 1.. },
        Operation::ProposeEvent { kind: ProposalKind::Damage, inputs: damage },
        Operation::ConstBool { out: tapped, value: true },
        Operation::ApplyAction { kind: ActionKind::SetObjectTapped, inputs, continuation_slot: None, item_bound: 1 },
        Operation::Return,
    ] if damage.as_slice() == [*player, *amount] && inputs.as_slice() == [*host, *tapped])
}

/// Preserve the action paid for as its own replacement-body facts.
pub(in super::super) fn replacement_action(
    cost: &ir::Cost,
) -> Option<Vec<super::super::bindings::DrawReplacementFact>> {
    let [
        ir::CostPart::PlayerAction {
            player: ir::PlayerRef::AbilityController,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    super::super::body::draw_replacement_facts(body)
}

/// Bind an unconditional resolution-time tap of one announced permanent.
/// The consumer must test this exact receipt and perform the tap atomically.
pub(super) fn tap_target_cost(
    scope: &super::super::bindings::Scope,
    player: &ir::PlayerRef,
    cost: &ir::Cost,
    optional: bool,
) -> Option<vizier_rules::Register> {
    use super::super::bindings::Resolution;
    if optional
        || scope.resolution != Resolution::Spell
        || !scope.emitter.body_is_empty()
        || !scope.bindings.single_permanent_target()
        || !matches!(player, ir::PlayerRef::AbilityController)
    {
        return None;
    }
    let [
        ir::CostPart::ChangeTapState {
            selections,
            symbol: false,
            tapped: true,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [
        ir::CostObjectSelection {
            choose: None,
            objects: ir::ObjectSet::One(ir::ObjectRef::Target { slot, index }),
        },
    ] = selections.as_slice()
    else {
        return None;
    };
    scope
        .bindings
        .target(slot.0, *index)
        .map(|target| target.register)
}

/// Lower the fixed, nonzero mana symbols that the resolution payment takes:
/// the payment asks for them as a casting payment does, with a hybrid symbol
/// paid by either of its colors (rule 107.4e). Other mana forms require their
/// own payment capability.
pub(in super::super) fn fixed_mana(
    lowering: &mut Lowering,
    operation: &ir::Operation,
    symbols: &[ir::ManaSymbol],
) -> Lowered<crate::ManaCostExpr> {
    let mut cost = Vec::new();
    for symbol in symbols {
        let lowered = lowering.field("cost", |lowering| {
            if matches!(
                symbol,
                ir::ManaSymbol::Generic(1..)
                    | ir::ManaSymbol::Color(..)
                    | ir::ManaSymbol::Hybrid(..)
            ) {
                super::super::activation::lower_symbol(lowering, symbol)
            } else {
                Err(lowering.refuse(
                    "ManaSymbol",
                    symbol,
                    NodeCapability::Engine("this mana symbol in a resolution payment"),
                ))
            }
        })?;
        cost.extend(lowered);
    }
    if cost.is_empty() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("resolution payment of no mana"),
        ));
    }
    Ok(crate::ManaCostExpr { symbols: cost })
}

/// The deployed dynamic payment evaluates the source's current or last-known
/// power as a generic cost. Other X expressions need their own contract.
pub(super) fn source_power_mana(part: &ir::CostPart) -> bool {
    matches!(part, ir::CostPart::ManaWithX {
        mana,
        x: Some(ir::Expr::ObjectProperty {
            object: ir::ObjectRef::Source,
            property: ir::Property::Power,
            information: ir::Information::CurrentOrLastKnown,
        }),
    } if matches!(mana.as_slice(), [ir::ManaSymbol::X]))
}

/// Lower the selected counter payment operand. The continuation owner must
/// consume the receipt before the frame can emit the deployed choice program.
pub(super) fn selected_counter_cost(cost: &ir::Cost) -> bool {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let [ir::CostPart::PutCounters(placements)] = cost.parts.as_slice() else {
        return false;
    };
    let [placement] = placements.as_slice() else {
        return false;
    };
    let ir::Recipients::Objects(ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: ir::ObjectFilter::AllOf(filters),
    }) = &placement.recipients
    else {
        return false;
    };
    matches!(
        placement.kind,
        oracle_ir::counter::CounterKind::PowerToughness(-1, -1)
    ) && matches!(placement.amount, ir::Expr::Constant(1))
        && matches!(&placement.selection, Some(selection)
            if matches!(selection.player, ir::PlayerRef::EventSubject)
                && matches!(selection.count, ir::Count::Exactly(ir::Expr::Constant(1))))
        && matches!(
            filters.as_slice(),
            [
                ir::ObjectFilter::CardType(CardType::Creature),
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::EventSubject))
            ] | [
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::EventSubject)),
                ir::ObjectFilter::CardType(CardType::Creature)
            ]
        )
}

/// Recognize the deployed program by its complete typed executable contract.
pub(in crate::oracle_node) fn entry_counter_amount(program: &vizier_rules::Program) -> Option<i64> {
    use vizier_rules::{Operation, ProposalKind};
    let [
        ..,
        Operation::If {
            else_operations, ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let [
        Operation::ConstInt { value: amount, .. },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            ..
        },
    ] = else_operations.as_slice()
    else {
        return None;
    };
    (*amount > 0 && *program == vizier_content_magic::land_entry_counter_choice::program(*amount))
        .then_some(*amount)
}

#[cfg(test)]
#[path = "payment_tests.rs"]
mod tests;

#[cfg(test)]
mod batch_tests {
    use super::super::super::{
        bindings::{Bindings, Resolution, Scope},
        body,
        context::Lowering,
    };
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

    fn batch() -> serde_json::Value {
        serde_json::json!({"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"BatchOptionalPayments","args":{
                "binding":0,"opportunities":{"kind":"Constant","args":1},
                "players":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}},
                "cost":{"parts":[{"PlayerAction":{"player":{"kind":"Bound","args":0},"body":{"instructions":[
                    {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"DealDamage","args":{
                        "source":{"kind":"Source"},"amount":{"kind":"Constant","args":4},
                        "recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"Bound","args":0}}},
                        "preventable":true,"rider":null,"additional":[]}}}}
                ]}}}]},"declined":null
            }}}},
            {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":0},"otherwise":{"instructions":[]},"then":{"instructions":[
                {"kind":"Effect","args":{"result":(u32::MAX-1),"operation":{"kind":"Sacrifice","args":{
                    "players":{"kind":"One","args":{"kind":"AbilityController"}},
                    "objects":{"kind":"One","args":{"kind":"Source"}},"choose":null
                }}}}
            ]}}}
        ]})
    }

    fn lower(value: serde_json::Value) -> Result<vizier_rules::Program, ()> {
        let body_ast: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            bindings: Bindings::with_source(),
            resolution: Resolution::Triggered,
            ..Scope::default()
        };
        body::lower_program(&mut Lowering::default(), &mut scope, &body_ast).map_err(|_| ())?;
        Ok(scope.emitter.finish(ProgramKind::TriggerResolution))
    }

    #[test]
    fn batch_payment_operands_and_receipt_are_checked() {
        let program = lower(batch()).unwrap();
        assert_eq!(program.parameters.len(), 1);
        assert_eq!(program.parameters[0].value_type, ValueType::Object);
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::BatchOptionalSacrificeOrDamage,
                continuation_slot: Some(0),
                ..
            }
        )));
        for (path, replacement) in [
            (
                "/instructions/0/args/operation/args/binding",
                serde_json::json!(2),
            ),
            (
                "/instructions/0/args/operation/args/opportunities/args",
                serde_json::json!(2),
            ),
            (
                "/instructions/0/args/operation/args/players",
                serde_json::json!({"kind":"All"}),
            ),
            (
                "/instructions/0/args/operation/args/cost/parts/0/PlayerAction/body/instructions/0/args/operation/args/preventable",
                serde_json::json!(false),
            ),
            (
                "/instructions/0/args/operation/args/cost/parts/0/PlayerAction/body/instructions/0/args/operation/args/source",
                serde_json::json!({"kind":"Target","args":{"slot":0,"index":0}}),
            ),
            (
                "/instructions/0/args/operation/args/cost/parts/0/PlayerAction/body/instructions/0/args/operation/args/recipients/args/args/args",
                serde_json::json!(7),
            ),
            ("/instructions/1/args/condition/args", serde_json::json!(9)),
            (
                "/instructions/1/args/then/instructions/0/args/operation/args/players",
                serde_json::json!({"kind":"All"}),
            ),
        ] {
            let mut value = batch();
            *value.pointer_mut(path).unwrap() = replacement;
            assert!(lower(value).is_err(), "accepted {path}");
        }
        let mut value = batch();
        value["instructions"].as_array_mut().unwrap().pop();
        assert!(lower(value).is_err(), "unconsumed payment");
    }

    fn sacrifice_or_damage() -> serde_json::Value {
        let mut value = batch();
        value["instructions"][0]["args"]["operation"]["args"]["players"] =
            serde_json::json!({"kind":"All"});
        let damage = value["instructions"][0]["args"]["operation"]["args"]["cost"].clone();
        value["instructions"][0]["args"]["operation"]["args"]["cost"] = serde_json::json!({"parts":[{"Choice":[
            {"parts":[{"Sacrifice":{"choose":{"Exactly":{"kind":"Constant","args":2}},
                "objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"CardType","args":"Land"}}}}}]}, damage
        ]}]});
        value["instructions"][0]["args"]["operation"]["args"]["cost"]["parts"][0]["Choice"][1]["parts"]
            [0]["PlayerAction"]["body"]["instructions"][0]["args"]["operation"]["args"]["amount"]
            ["args"] = serde_json::json!(5);
        value["instructions"][1]["args"]["then"]["instructions"][0]["args"]["operation"] = serde_json::json!({"kind":"Destroy","args":{"objects":{"kind":"One","args":{"kind":"Source"}},"regeneration":true}});
        value
    }

    #[test]
    fn batch_sacrifice_damage_operands_and_refusals() {
        let program = lower(sacrifice_or_damage()).unwrap();
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::Select {
                selector: vizier_rules::SelectorKind::ObjectsInRegionByCardType,
                ..
            }
        )));
        for n in [2, 5, i64::from(crate::PermanentType::Land.runtime_bit())] {
            assert!(
                program
                    .operations
                    .iter()
                    .any(|op| matches!(op, Operation::ConstInt { value, .. } if *value == n))
            );
        }
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::BatchOptionalSacrificeOrDamage,
                continuation_slot: Some(0),
                ..
            }
        )));
        for (path, replacement) in [
            (
                "/instructions/0/args/operation/args/cost/parts/0/Choice/0/parts/0/Sacrifice/objects/args/scope",
                serde_json::json!({"Shared":"Graveyard"}),
            ),
            (
                "/instructions/0/args/operation/args/cost/parts/0/Choice/0/parts/0/Sacrifice/choose/Exactly/args",
                serde_json::json!(0),
            ),
            (
                "/instructions/1/args/then/instructions/0/args/operation/args/regeneration",
                serde_json::json!(false),
            ),
            ("/instructions/1/args/condition/args", serde_json::json!(1)),
        ] {
            let mut value = sacrifice_or_damage();
            *value.pointer_mut(path).unwrap() = replacement;
            assert!(lower(value).is_err(), "accepted {path}");
        }
    }

    #[test]
    fn worms_batch_normal_compilation_and_catalog() {
        use super::super::super::CompilePath;
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"9638ec0c-c8bf-4aa5-a7ca-8677e4b9f241", "name":"Worms of the Earth",
            "layout":"normal", "mana_cost":"{2}{B}{B}{B}", "type_line":"Enchantment", "colors":["B"],
            "oracle_text":"Players can't play lands.\nLands can't enter the battlefield.\nAt the beginning of each upkeep, any player may sacrifice two lands of their choice or have this enchantment deal 5 damage to that player. If a player does either, destroy this enchantment."
        })).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        assert_eq!(
            vizier_content_magic::decode_static_restriction(&card.abilities[0].program),
            Ok(vizier_content_magic::StaticRestriction::PlayersCantPlayLands)
        );
        assert_eq!(
            vizier_content_magic::decode_static_restriction(&card.abilities[1].program),
            Ok(vizier_content_magic::StaticRestriction::LandsCantEnterBattlefield)
        );
        assert_eq!(
            card.abilities[2].program,
            lower(sacrifice_or_damage()).unwrap()
        );
        let trigger = card.abilities[2].spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.step, Some(crate::TriggerStep::Upkeep));
        assert_eq!(trigger.controller_scope, crate::TriggerControllerScope::Any);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn batch_payment_normal_compilation_and_catalog() {
        use super::super::super::CompilePath;
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"b582e485-c024-47f0-ad6f-b918d32288ba", "name":"Vexing Devil",
            "layout":"normal", "mana_cost":"{R}", "type_line":"Creature — Devil", "power":"4", "toughness":"3",
            "oracle_text":"When this creature enters, any opponent may have it deal 4 damage to them. If a player does, sacrifice this creature."
        })).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let ability = &card.abilities[0];
        assert_eq!(ability.program, lower(batch()).unwrap());
        assert!(ability.spec.trigger.is_some());
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[cfg(test)]
mod selected_counter_tests {
    use super::*;
    use crate::oracle_node::CompilePath;

    fn body() -> serde_json::Value {
        serde_json::json!({"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{
                "player":{"kind":"EventSubject"},"optional":true,"cost":{"parts":[{"PutCounters":[{
                    "amount":{"kind":"Constant","args":1},"kind":{"PowerToughness":[-1,-1]},
                    "recipients":{"kind":"Objects","args":{"kind":"Zone","args":{
                        "kind":"Permanent","scope":{"Shared":"Battlefield"},"filter":{"kind":"AllOf","args":[
                            {"kind":"CardType","args":"Creature"},
                            {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"EventSubject"}}}
                        ]}}}},"selection":{"count":{"Exactly":{"kind":"Constant","args":1}},"player":{"kind":"EventSubject"}}
                }]}]}}}}},
            {"kind":"If","args":{"condition":{"kind":"Not","args":{"kind":"PaymentChosen","args":0}},
                "otherwise":{"instructions":[]},"then":{"instructions":[{"kind":"Effect","args":{
                    "result":u32::MAX,"operation":{"kind":"DealDamage","args":{"source":{"kind":"Source"},
                        "recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"EventSubject"}}},
                        "amount":{"kind":"Constant","args":3},"preventable":true,"rider":null,"additional":[]}}
                }}]}}}
        ]})
    }

    fn lower(value: serde_json::Value) -> Result<vizier_rules::Program, ()> {
        use crate::oracle_node::bindings::{Bindings, EventPlayer, Resolution, Scope};
        let ast: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            event_player: EventPlayer::EntryActor,
            bindings: Bindings::with_source(),
            ..Scope::default()
        };
        crate::oracle_node::body::lower_program(&mut Lowering::default(), &mut scope, &ast)
            .map_err(|_| ())?;
        assert_eq!(
            scope.object_choice,
            Some(crate::compiler_land_counter_choice::resolution_object_choice())
        );
        Ok(scope
            .emitter
            .finish(vizier_rules::ProgramKind::TriggerResolution))
    }

    #[test]
    fn selected_counter_receipt_checks_each_operand() {
        assert_eq!(entry_counter_amount(&lower(body()).unwrap()), Some(3));
        for (path, value) in [
            (
                "/instructions/0/args/operation/args/player/kind",
                serde_json::json!("AbilityController"),
            ),
            (
                "/instructions/0/args/operation/args/optional",
                serde_json::json!(false),
            ),
            (
                "/instructions/0/args/operation/args/cost/parts/0/PutCounters/0/amount/args",
                serde_json::json!(2),
            ),
            (
                "/instructions/0/args/operation/args/cost/parts/0/PutCounters/0/selection/player/kind",
                serde_json::json!("AbilityController"),
            ),
            (
                "/instructions/1/args/condition/args/args",
                serde_json::json!(1),
            ),
            (
                "/instructions/1/args/then/instructions/0/args/operation/args/recipients/args/args/kind",
                serde_json::json!("AbilityController"),
            ),
            (
                "/instructions/1/args/then/instructions/0/args/operation/args/preventable",
                serde_json::json!(false),
            ),
        ] {
            let mut input = body();
            *input.pointer_mut(path).unwrap() = value;
            assert!(lower(input).is_err(), "accepted {path}");
        }
        let mut input = body();
        input["instructions"].as_array_mut().unwrap().pop();
        assert!(lower(input).is_err());
    }

    #[test]
    fn chant_entry_program_and_catalog() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for (land, mana, payment) in [
            ("Swamp", "G", "the player puts"),
            ("Forest", "B", "they put"),
        ] {
            let text = format!(
                "At the beginning of your upkeep, sacrifice this enchantment unless you pay {{{mana}}}.\nWhenever a player puts a {land} onto the battlefield, this enchantment deals 3 damage to that player unless {payment} a -1/-1 counter on a creature they control."
            );
            let source = crate::oracle_node::tests::probe_source("Enchantment", &text);
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(
                path,
                CompilePath::Node,
                "{land}: {:?}",
                compiler.audit_nodes(&source)
            );
            let card = result.unwrap();
            let ability = &card.abilities[1];
            assert_eq!(entry_counter_amount(&ability.program), Some(3));
            assert_eq!(
                ability.trigger_captures.as_deref(),
                Some(&[crate::TriggerCapture::BattlefieldEntryActor][..])
            );
            assert!(ability.spec.targets.is_empty());
            let trigger = ability.spec.trigger.as_ref().unwrap();
            assert_eq!(trigger.from_zone, None);
            assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Battlefield));
            assert_eq!(trigger.controller_scope, crate::TriggerControllerScope::Any);
            assert_eq!(
                trigger.object_filter,
                Some(crate::TargetSpecPredicate::PermanentSubtype(
                    land.to_owned()
                ))
            );
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
            assert_eq!(
                vizier_content_magic::land_entry_counter_choice::ability_amount(
                    &catalog,
                    &catalog.abilities[1]
                ),
                Some(3)
            );
        }
    }
}

#[cfg(test)]
mod tap_mana_tests {
    use crate::oracle_node::{
        CompilePath,
        bindings::{Resolution, Scope},
        body,
        context::Lowering,
        targets,
    };
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ActionKind, Operation, ProgramKind};

    fn announcement() -> ir::Announcement {
        serde_json::from_value(serde_json::json!({"modes":null,"targets":[{
            "chooser":null,"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},
            "distribute":null,"filter":{"kind":"AllOf","args":[
                {"kind":"CardType","args":"Creature"},
                {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}},
                {"kind":"Not","args":{"kind":"Tapped"}}
            ]},"kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},"players":null,"slot":0
        }]})).unwrap()
    }

    fn program() -> serde_json::Value {
        serde_json::json!({"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{
                "player":{"kind":"AbilityController"},"optional":false,"cost":{"parts":[{"ChangeTapState":{
                    "selections":[{"choose":null,"objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}}],
                    "symbol":false,"tapped":true}}]}}}}},
            {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":0},"otherwise":{"instructions":[]},"then":{"instructions":[
                {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"AddMana","args":{
                    "players":{"kind":"One","args":{"kind":"AbilityController"}},"restriction":null,
                    "mana":{"Repeat":{"amount":{"kind":"ObjectProperty","args":{"information":"CurrentOrLastKnown",
                        "object":{"kind":"Target","args":{"slot":0,"index":0}},"property":"ManaValue"}},
                        "choice":"Once","production":{"Amount":{"amount":{"kind":"Constant","args":1},"color":"Colorless"}}}}
                }}}}
            ]}}}
        ]})
    }

    fn lower(value: serde_json::Value) -> Result<vizier_rules::Program, ()> {
        let program: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Spell,
            ..Scope::default()
        };
        let mut lowering = Lowering::default();
        targets::lower_announcement_with_object_groups(
            &mut lowering,
            &mut scope,
            &announcement(),
            false,
            false,
        )
        .map_err(|_| ())?;
        scope.emitter.begin_body();
        body::lower_program(&mut lowering, &mut scope, &program).map_err(|_| ())?;
        Ok(scope.emitter.finish(ProgramKind::Resolution))
    }

    #[test]
    fn tap_mana_receipt_validates_operands_and_bindings() {
        let lowered = lower(program()).unwrap();
        assert!(
            lowered
                .operations
                .iter()
                .any(|op| matches!(op, Operation::ApplyAction {
            kind: ActionKind::TapTargetForManaValue, inputs, continuation_slot: None, item_bound: 1
        } if inputs.len() == 3))
        );
        for (path, value) in [
            (
                "/instructions/0/args/operation/args/cost/parts/0/ChangeTapState/symbol",
                serde_json::json!(true),
            ),
            ("/instructions/1/args/condition/args", serde_json::json!(1)),
            (
                "/instructions/1/args/then/instructions/0/args/operation/args/mana/Repeat/amount/args/object/args/index",
                serde_json::json!(1),
            ),
            (
                "/instructions/1/args/then/instructions/0/args/operation/args/mana/Repeat/amount/args/property",
                serde_json::json!("Power"),
            ),
            (
                "/instructions/1/args/then/instructions/0/args/operation/args/mana/Repeat/production/Amount/amount/args",
                serde_json::json!(2),
            ),
        ] {
            let mut input = program();
            *input.pointer_mut(path).unwrap() = value;
            assert!(lower(input).is_err(), "accepted {path}");
        }
        let mut input = program();
        input["instructions"].as_array_mut().unwrap().pop();
        assert!(lower(input).is_err());
        let mut input = program();
        let intervening = input["instructions"][1]["args"]["then"]["instructions"][0].clone();
        input["instructions"]
            .as_array_mut()
            .unwrap()
            .insert(1, intervening);
        assert!(lower(input).is_err());
        let mut input = program();
        let extra = input["instructions"][1]["args"]["then"]["instructions"][0].clone();
        input["instructions"][1]["args"]["then"]["instructions"]
            .as_array_mut()
            .unwrap()
            .push(extra);
        assert!(lower(input).is_err());
    }

    #[test]
    fn energy_tap_normal_program_and_catalog() {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"106ae855-574b-411d-8689-cbb9eeb4f602", "name":"Energy Tap",
            "layout":"normal", "mana_cost":"{U}", "type_line":"Sorcery", "colors":["U"],
            "oracle_text":"Tap target untapped creature you control. If you do, add an amount of {C} equal to that creature's mana value."
        })).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = card.unwrap();
        let operations = &card.abilities[0].program.operations;
        let [
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt { out: kind, value },
            Operation::ApplyAction {
                kind: ActionKind::TapTargetForManaValue,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = operations.as_slice()
        else {
            panic!("unexpected energy payment program: {operations:?}");
        };
        assert_eq!(*value, crate::ManaColor::Colorless as i64);
        assert_eq!(inputs[0], *target);
        assert_eq!(inputs[2], *kind);
        assert_eq!(inputs[1].value_type, vizier_rules::ValueType::Player);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let ability = &catalog.abilities[0];
        let program = catalog
            .program(ability.programs.resolution.unwrap())
            .unwrap();
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::TapTargetForManaValue,
                ..
            }
        )));
    }
}

#[cfg(test)]
mod attached_payment_tests {
    use super::super::super::CompilePath;
    use vizier_rules::{Operation, ProposalKind, ValueType};

    #[test]
    fn attached_payment_normal_programs_and_catalog() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for (text, amount, sacrifice) in [
            (
                "Enchant artifact\nAt the beginning of the upkeep of enchanted artifact's controller, this Aura deals 2 damage to that player unless they sacrifice that artifact.",
                2,
                true,
            ),
            (
                "Enchant creature\nWhenever enchanted creature becomes tapped, this Aura deals 3 damage to that creature's controller unless that player pays {3}.",
                3,
                false,
            ),
        ] {
            let source = crate::oracle_node::tests::probe_source("Enchantment — Aura", text);
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(
                path,
                CompilePath::Node,
                "{:?}",
                compiler.audit_nodes(&source)
            );
            let card = result.unwrap();
            let ability = card
                .abilities
                .iter()
                .find(|a| a.spec.trigger.is_some())
                .unwrap();
            let trigger = ability.spec.trigger.as_ref().unwrap();
            assert_eq!(trigger.subject, crate::TriggerSubject::AttachedObject);
            assert!(ability.uses_attached_object);
            if sacrifice {
                let cost = trigger.resolution_sacrifice.as_ref().unwrap();
                assert_eq!(cost.controller, crate::TriggerPlayer::ActivePlayer);
                assert_eq!(
                    cost.effect_on,
                    crate::ResolutionSacrificeOutcome::DeclinedOrUnavailable
                );
            } else {
                let cost = trigger.resolution_payment.as_ref().unwrap();
                assert_eq!(cost.payer, crate::TriggerPlayer::SubjectController);
                assert_eq!(cost.effect_on, crate::ResolutionPaymentOutcome::Declined);
                assert!(
                    matches!(&cost.cost, crate::ResolutionPaymentCostSpec::Fixed(mana)
                    if mana.symbols == [crate::ManaSymbol::Generic(3)])
                );
            }
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
            let ability = catalog
                .abilities
                .iter()
                .find(|a| a.trigger.is_some())
                .unwrap();
            let program = catalog
                .program(ability.programs.resolution.unwrap())
                .unwrap();
            let first = program.parameters[0];
            let player = if sacrifice {
                assert_eq!(first.value_type, ValueType::Player);
                first
            } else {
                assert_eq!(first.value_type, ValueType::Object);
                program
                    .operations
                    .iter()
                    .find_map(|op| {
                        if let Operation::Query {
                            out,
                            kind: vizier_rules::QueryKind::Controller,
                            inputs,
                        } = op
                            && inputs.as_slice() == [first]
                        {
                            Some(*out)
                        } else {
                            None
                        }
                    })
                    .unwrap()
            };
            if sacrifice {
                assert_eq!(program.parameters[1].value_type, ValueType::Object);
                assert_eq!(
                    ability.trigger.as_ref().unwrap().captures,
                    [vizier_content_magic::TriggerCapture::StepAttachedObject]
                );
            }
            let mut amount_register = None;
            let mut damaged_player = None;
            for operation in &program.operations {
                if let Operation::ConstInt { out, value } = operation
                    && *value == amount
                {
                    amount_register = Some(*out);
                }
                if let Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs,
                } = operation
                {
                    damaged_player = Some(inputs.clone());
                }
            }
            assert_eq!(
                damaged_player.unwrap(),
                vec![player, amount_register.unwrap()]
            );
        }
    }

    #[test]
    fn attached_payment_rejects_wrong_receipt_and_unconsumed_cost() {
        use crate::oracle_node::{
            bindings::{Bindings, EventPlayer, Resolution, Scope},
            context::Lowering,
            event_subject::ObservedPermanent,
        };
        use oracle_ir_grammar::model::ir;
        let json = serde_json::json!({"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{
                "player":{"kind":"EventSubject"},"optional":true,"cost":{"parts":[{"Sacrifice":{
                    "choose":null,"objects":{"kind":"One","args":{"kind":"EventSubject"}}
                }}]}}}}},
            {"kind":"If","args":{"condition":{"kind":"Not","args":{"kind":"PaymentChosen","args":1}},
                "otherwise":{"instructions":[]},"then":{"instructions":[{"kind":"Effect","args":{
                    "result":u32::MAX,"operation":{"kind":"DealDamage","args":{"source":{"kind":"Source"},
                        "recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"EventSubject"}}},
                        "amount":{"kind":"Constant","args":2},"preventable":true,"rider":null,"additional":[]}}
                }}]}}}
        ]});
        for remove in [false, true] {
            let mut value = json.clone();
            if remove {
                value["instructions"].as_array_mut().unwrap().pop();
            }
            let ast: ir::Program = serde_json::from_value(value).unwrap();
            let mut scope = Scope {
                resolution: Resolution::Triggered,
                event_player: EventPlayer::TurnPlayer,
                observed_permanent: Some(ObservedPermanent::StepHost),
                bindings: Bindings::with_source(),
                ..Scope::default()
            };
            assert!(
                crate::oracle_node::body::lower_program(&mut Lowering::default(), &mut scope, &ast)
                    .is_err()
            );
        }
    }
}

#[cfg(test)]
mod discard_hand_tests {
    use super::*;
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, Operation, ProposalKind};

    fn body() -> serde_json::Value {
        serde_json::json!({"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{
                "player":{"kind":"AbilityController"},"cost":{"parts":["DiscardHand"]},"optional":true}}}},
            {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":0},"otherwise":{"instructions":[]},"then":{"instructions":[
                {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Draw","args":{
                    "players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Constant","args":3}}}}}
            ]}}}
        ]})
    }

    /// Whether the hand is discarded before the draw, in one block.
    fn discard_then_draw(operations: &[Operation]) -> Option<bool> {
        let discard = operations.iter().position(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::DiscardHand,
                    ..
                }
            )
        });
        let draw = operations.iter().position(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    ..
                }
            )
        });
        if let (Some(discard), Some(draw)) = (discard, draw) {
            return Some(discard < draw);
        }
        operations
            .iter()
            .flat_map(vizier_rules::register_flow::blocks)
            .find_map(discard_then_draw)
    }

    fn lower(value: serde_json::Value) -> Result<vizier_rules::Program, ()> {
        let ast: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = crate::oracle_node::bindings::Scope {
            resolution: crate::oracle_node::bindings::Resolution::Triggered,
            ..Default::default()
        };
        crate::oracle_node::body::lower_program(&mut Lowering::default(), &mut scope, &ast)
            .map_err(|_| ())?;
        Ok(scope
            .emitter
            .finish(vizier_rules::ProgramKind::TriggerResolution))
    }

    #[test]
    fn discard_hand_receipt_checks_operands() {
        let program = lower(body()).unwrap();
        assert!(vizier_rules::choice_prefix::staged_sequence(&program));
        assert_eq!(discard_then_draw(&program.operations), Some(true));
        let mut other_receipt = body();
        *other_receipt
            .pointer_mut("/instructions/1/args/condition/args")
            .unwrap() = serde_json::json!(1);
        assert!(lower(other_receipt).is_err());
        // A mandatory discard makes no offer.
        let mut mandatory = body();
        *mandatory
            .pointer_mut("/instructions/0/args/operation/args/optional")
            .unwrap() = serde_json::json!(false);
        let mandatory = lower(mandatory).unwrap();
        assert!(
            !mandatory
                .operations
                .iter()
                .any(|operation| matches!(operation, Operation::Choose { .. }))
        );
        let mut ast = body();
        ast["instructions"].as_array_mut().unwrap().pop();
        assert!(lower(ast).is_err());
    }

    #[test]
    fn graveyard_entry_discard_hand_normal_catalog() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let mut sources =
            include_str!("../../../../fixtures/cards/foundation-meld-exemplars.jsonl")
                .lines()
                .map(|line| serde_json::from_str::<crate::CardSource>(line).unwrap())
                .filter(|source| {
                    matches!(
                        source.name.as_str(),
                        "Phyrexian Dragon Engine"
                            | "Mishra, Claimed by Gix"
                            | "Mishra, Lost to Phyrexia"
                    )
                })
                .map(|source| (source.name.clone(), source))
                .collect::<std::collections::BTreeMap<_, _>>();
        let source = sources.remove("Phyrexian Dragon Engine").unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = card
            .abilities
            .iter()
            .find(|ability| discard_then_draw(&ability.program.operations) == Some(true))
            .unwrap();
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Graveyard));
        assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Battlefield));
        assert_eq!(
            trigger.observation_condition,
            Some(crate::TriggerObservationCondition::FromSourceControllersZone)
        );
        let unearth = card
            .abilities
            .iter()
            .find(|ability| {
                ability.spec.activation.is_some()
                    && ability.program.operations.iter().any(|operation| {
                        matches!(
                            operation,
                            Operation::ApplyAction {
                                kind: ActionKind::Unearth,
                                ..
                            }
                        )
                    })
            })
            .unwrap();
        assert_eq!(unearth.spec.active_zones, [crate::AbilityZone::Graveyard]);
        let mut cards = vec![card];
        for source in sources.values() {
            cards.push(compiler.compile(source, &rules).unwrap());
        }
        let linked = crate::ruleset_for_cards(&rules, &cards).unwrap();
        let catalog = crate::build_catalog(cards, &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let dragon = catalog.id_for_name("Phyrexian Dragon Engine").unwrap();
        let pair = catalog.meld_pair(dragon).unwrap();
        assert_eq!(
            pair.result,
            catalog.id_for_name("Mishra, Lost to Phyrexia").unwrap()
        );
    }
}

/// Bind one payment made by the current player in an all-player loop.
#[cfg(test)]
mod counter_choice_tests {
    use super::*;
    use crate::oracle_node::CompilePath;
    use vizier_rules::{Operation, ProposalKind, ValueType};

    fn source() -> crate::CardSource {
        serde_json::from_value(serde_json::json!({
            "oracle_id":"85255c26-4e74-4cf0-91a6-78ddba5abdc6",
            "name":"Tetravus", "layout":"normal", "mana_cost":"{6}",
            "type_line":"Artifact Creature — Construct", "power":"1", "toughness":"1",
            "keywords":["Flying"],
            "oracle_text":"Flying\nThis creature enters with three +1/+1 counters on it.\nAt the beginning of your upkeep, you may remove any number of +1/+1 counters from this creature. If you do, create that many 1/1 colorless Tetravite artifact creature tokens. They each have flying and \"This token can't be enchanted.\"\nAt the beginning of your upkeep, you may exile any number of tokens created with this creature. If you do, put that many +1/+1 counters on this creature."
        })).unwrap()
    }

    #[test]
    fn tetravus_counter_payment_creates_tokens_with_bound_quantity() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = source();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = card.unwrap();
        assert_eq!(card.tokens.len(), 1);
        let token = &card.tokens[0];
        assert_eq!(token.spec.subtypes, ["Tetravite"]);
        assert_eq!(token.spec.keywords, [crate::GrantedKeyword::Flying]);
        assert!(matches!(
            crate::decode_static_operation(&token.abilities[0].program),
            Ok(crate::StaticOperation::AuraAttachmentRestriction {
                source_attachment_exempt: false,
                preserve_existing: false,
            })
        ));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let ability = catalog
            .abilities
            .iter()
            .find(|ability| {
                matches!(
                    ability.resolution_payment.as_ref().map(|p| &p.cost),
                    Some(crate::ResolutionPaymentCost::SourceCounters { .. })
                )
            })
            .unwrap();
        let choice = ability.resolution_number_choice.as_ref().unwrap();
        assert_eq!(
            choice.minimum,
            crate::ResolutionNumberExpression::Constant(0)
        );
        assert_eq!(
            choice.maximum,
            crate::ResolutionNumberExpression::SourceCounterCount {
                counter: crate::CounterKind::PlusOnePlusOne,
            }
        );
        let program = catalog
            .program(ability.programs.resolution.unwrap())
            .unwrap();
        let count = program
            .parameters
            .iter()
            .find(|p| p.value_type == ValueType::Int)
            .unwrap();
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::ProposeEvent { kind: ProposalKind::CreateToken, inputs }
                if inputs.len() == 3 && inputs[2] == *count)));
        assert_eq!(ability.token_definitions.len(), 1);
    }

    #[test]
    fn source_counter_reward_reads_only_its_paid_component() {
        use crate::oracle_node::bindings::{Bindings, Resolution, Scope};
        use crate::oracle_node::body::lower_program;
        use oracle_ir::counter::CounterKind;

        let source = ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source));
        let payment = ir::Instruction::Effect {
            result: ir::ResultId(7),
            operation: ir::Operation::PayCost {
                player: ir::PlayerRef::AbilityController,
                optional: true,
                cost: ir::Cost {
                    parts: vec![ir::CostPart::RemoveCounters {
                        removals: vec![ir::CounterRemoval {
                            player: ir::PlayerRef::AbilityController,
                            recipients: source.clone(),
                            kind: Some(CounterKind::PowerToughness(1, 1)),
                            amount: ir::CounterAmount::Count(ir::Count::AnyNumber),
                            selection: None,
                        }],
                    }],
                },
            },
        };
        let lower = |payment_ref, component, condition| {
            let reward = ir::Instruction::Effect {
                result: ir::ResultId(8),
                operation: ir::Operation::PutCounters {
                    placements: vec![ir::CounterPlacement {
                        recipients: source.clone(),
                        kind: CounterKind::PowerToughness(1, 1),
                        amount: ir::Expr::PaidCountersRemoved {
                            payment: payment_ref,
                            component,
                        },
                        selection: None,
                    }],
                },
            };
            let program = ir::Program {
                instructions: vec![
                    payment.clone(),
                    ir::Instruction::If {
                        condition,
                        then: ir::Program {
                            instructions: vec![reward],
                        },
                        otherwise: ir::Program {
                            instructions: vec![],
                        },
                    },
                ],
            };
            let mut scope = Scope {
                bindings: Bindings::with_source(),
                resolution: Resolution::Triggered,
                source_event: true,
                step_event: true,
                ..Scope::default()
            };
            let result = lower_program(&mut Lowering::default(), &mut scope, &program);
            assert!(scope.removed_counter_count.is_none());
            result.map(|()| {
                scope
                    .emitter
                    .finish(vizier_rules::ProgramKind::TriggerResolution)
            })
        };
        let paid = || ir::Condition::PaymentChosen(ir::ResultId(7));
        let receipt = |id| ir::PaymentRef::Resolution(ir::ResultId(id));
        let program = lower(receipt(7), vec![0], paid()).unwrap();
        let [source, amount] = program.parameters.as_slice() else {
            panic!("expected source and removed count");
        };
        assert_eq!(source.value_type, ValueType::Target);
        assert_eq!(amount.value_type, ValueType::Int);
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::ProposeEvent { kind: ProposalKind::CounterChange, inputs }
                if matches!(inputs.as_slice(), [recipient, _, count]
                    if recipient == source && count == amount))));
        assert!(lower(receipt(8), vec![0], paid()).is_err());
        assert!(lower(receipt(7), vec![1], paid()).is_err());
        assert!(lower(receipt(7), vec![0, 0], paid()).is_err());
        assert!(lower(ir::PaymentRef::Activation, vec![0], paid()).is_err());
        assert!(lower(receipt(7), vec![0], ir::Condition::Not(Box::new(paid()))).is_err());
    }

    #[test]
    fn source_counter_choice_requires_exact_actor_source_and_any_count() {
        let value = serde_json::json!({"parts":[{"RemoveCounters":{"removals":[{
            "amount":{"Count":"AnyNumber"},"kind":{"PowerToughness":[1,1]},
            "player":{"kind":"AbilityController"},
            "recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Source"}}},
            "selection":null
        }]}}]});
        let parse = |value| serde_json::from_value::<ir::Cost>(value).unwrap();
        assert_eq!(
            source_counter_choice(&parse(value.clone())),
            Some(crate::CounterKind::PlusOnePlusOne)
        );
        for (pointer, replacement) in [
            (
                "/parts/0/RemoveCounters/removals/0/player/kind",
                serde_json::json!("EventSubject"),
            ),
            (
                "/parts/0/RemoveCounters/removals/0/recipients/args/args/kind",
                serde_json::json!("EventSubject"),
            ),
            (
                "/parts/0/RemoveCounters/removals/0/amount",
                serde_json::json!({"Count":{"Exactly":{"kind":"Constant","args":1}}}),
            ),
        ] {
            let mut changed = value.clone();
            *changed.pointer_mut(pointer).unwrap() = replacement;
            assert!(
                source_counter_choice(&parse(changed)).is_none(),
                "{pointer}"
            );
        }
    }
}

pub(super) fn pay_source_counters(
    lowering: &mut Lowering,
    scope: &mut super::Scope,
    pair: &super::Payment<'_>,
    counter: crate::CounterKind,
) -> Lowered<()> {
    use super::{Operation, ProposalKind, ValueType, branch};
    scope.removed_counter_count = Some((pair.receipt, None));
    let lowered = branch(lowering, scope, "then", pair.then);
    let receipt = scope.removed_counter_count.take();
    let operations = lowered?;
    let valid = match (receipt, operations.as_slice()) {
        (
            Some((result, Some(amount))),
            [
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    inputs,
                },
            ],
        ) if result == pair.receipt => matches!(inputs.as_slice(), [definition, player, count]
            if definition.value_type == ValueType::Definition
                && *player == scope.controller() && *count == amount),
        (
            Some((result, Some(amount))),
            [
                Operation::ConstInt { out: kind, .. },
                Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    inputs,
                },
            ],
        ) if result == pair.receipt => scope
            .source()
            .is_some_and(|source| inputs.as_slice() == [source, *kind, amount]),
        // Paying zero still takes the paid branch. A fixed reward reads
        // only the decision, so the program needs no integer parameter.
        (
            Some((result, None)),
            [
                Operation::ConstInt { out: amount, value },
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs,
                },
            ],
        ) if result == pair.receipt => {
            *value > 0 && inputs.as_slice() == [scope.controller(), *amount]
        }
        _ => false,
    };
    if !valid {
        return Err(lowering.refuse(
            "Program",
            pair.then,
            NodeCapability::Engine("removed counter payment continuation"),
        ));
    }
    for operation in operations {
        scope.emitter.push(operation);
    }
    let variable = 1;
    scope.number_choice = Some(Box::new(crate::ResolutionNumberChoiceDefinition {
        variable,
        minimum: crate::ResolutionNumberExpression::Constant(0),
        maximum: crate::ResolutionNumberExpression::SourceCounterCount { counter },
    }));
    scope.payment = Some(crate::ResolutionPaymentSpec {
        cost: crate::ResolutionPaymentCostSpec::SourceCounters {
            counter,
            amount: crate::ResolutionNumberExpression::ResolutionVariable { variable },
        },
        payer: crate::TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    Ok(())
}

/// Lower both payment outcomes independently and retain the declined program
/// for the deployed resolution-payment stage. Each outcome must create the
/// same continuous contribution; the stage supplies only source and ability
/// inputs and cannot suspend within either outcome.
pub(super) fn continuous_branches(
    lowering: &mut Lowering,
    scope: &mut super::Scope,
    operation: &ir::Operation,
    pair: &super::Payment<'_>,
) -> Option<Lowered<()>> {
    use super::super::bindings::{Bindings, Extent, Resolution, Scope};
    use vizier_rules::{ActionKind, ActionSuspension, Capability, ProgramKind, ValueType};
    if scope.resolution != Resolution::Triggered
        || !scope.source_event
        || scope.extent != Extent::Whole
        || scope.bindings.announces()
        || !scope.bindings.has_source()
        || !scope.emitter.body_is_empty()
        || scope.payment.is_some()
        || scope.payment_alternate.is_some()
        || !pair.optional
        || !matches!(pair.player, ir::PlayerRef::AbilityController)
        || pair.then.instructions.len() != 1
        || pair.otherwise.instructions.len() != 1
    {
        return None;
    }
    let [ir::CostPart::Mana(symbols)] = pair.cost.parts.as_slice() else {
        return None;
    };
    let (accepted, declined) = if pair.negated {
        (pair.otherwise, pair.then)
    } else {
        (pair.then, pair.otherwise)
    };
    let result = (|| {
        let cost = fixed_mana(lowering, operation, symbols)?;
        super::body::lower_program(lowering, scope, accepted)?;
        let mut alternate = Scope {
            resolution: Resolution::Triggered,
            source_event: true,
            bindings: Bindings::with_source(),
            ..Scope::default()
        };
        super::body::lower_program(lowering, &mut alternate, declined)?;
        let paid_program = scope.emitter.clone().finish(ProgramKind::TriggerResolution);
        let declined_program = alternate.emitter.finish(ProgramKind::TriggerResolution);
        let safe = |program: &vizier_rules::Program| {
            !program
                .required_capabilities
                .contains(&Capability::PlayerDecision)
                && vizier_rules::inspect_invocations(program)
                    .actions
                    .iter()
                    .all(|action| {
                        action.kind == ActionKind::CreateContinuousEffect
                            && matches!(
                                action
                                    .kind
                                    .invocation_suspension(action.integer_inputs.len()),
                                ActionSuspension::Never
                            )
                    })
        };
        let paid_inputs = paid_program
            .parameters
            .iter()
            .map(|p| p.value_type)
            .collect::<Vec<_>>();
        let declined_inputs = declined_program
            .parameters
            .iter()
            .map(|p| p.value_type)
            .collect::<Vec<_>>();
        if scope.continuous.len() != 1
            || scope.continuous != alternate.continuous
            || scope.keywords != alternate.keywords
            || paid_program.captures != declined_program.captures
            || paid_inputs.as_slice() != [ValueType::Target, ValueType::Ability]
            || declined_inputs.as_slice() != [ValueType::Ability, ValueType::Object]
            || !safe(&paid_program)
            || !safe(&declined_program)
            || !scope.tokens.is_empty()
            || !alternate.tokens.is_empty()
            || alternate.payment.is_some()
            || alternate.optional_resolution
        {
            return Err(lowering.refuse(
                "Program",
                declined,
                NodeCapability::Engine("payment continuous outcomes"),
            ));
        }
        scope.payment_alternate = Some(declined_program);
        scope.payment = Some(crate::ResolutionPaymentSpec {
            cost: crate::ResolutionPaymentCostSpec::Fixed(cost),
            payer: crate::TriggerPlayer::AbilityController,
            effect_on: crate::ResolutionPaymentOutcome::Paid,
            repetition: crate::ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: Vec::new(),
        });
        Ok(())
    })();
    Some(result)
}

#[cfg(test)]
mod continuous_payment_tests {
    use super::*;
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, ObjectRelationKind, Operation, SelectorKind};

    fn body() -> serde_json::Value {
        serde_json::json!({"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{
                "player":{"kind":"AbilityController"},"optional":true,
                "cost":{"parts":[{"Mana":[{"Generic":1},{"Color":"Green"}]}]}}}}},
            {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":0},
                "then":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,
                    "operation":{"kind":"CreateContinuousEffect","args":{
                        "source":{"kind":"Source"},"affected":{"Objects":{"kind":"One","args":{"kind":"Source"}}},
                        "changes":[{"kind":"GrantKeyword","args":{"kind":"FirstStrike"}}],
                        "duration":"EndOfTurn","evaluation":"Snapshot"}}}}]},
                "otherwise":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX - 1,
                    "operation":{"kind":"CreateContinuousEffect","args":{
                        "source":{"kind":"Source"},"affected":{"Objects":{"kind":"Zone","args":{
                            "kind":"Permanent","scope":{"Shared":"Battlefield"},"filter":{"kind":"AllOf","args":[
                                {"kind":"CardType","args":"Creature"},{"kind":"AnyOf","args":[
                                    {"kind":"BlockedByObject","args":{"kind":"Source"}},
                                    {"kind":"BlockingObject","args":{"kind":"Source"}}]}]}}}},
                        "changes":[{"kind":"GrantKeyword","args":{"kind":"FirstStrike"}}],
                        "duration":"EndOfTurn","evaluation":"Snapshot"}}}}]}}}
        ]})
    }

    fn lower(value: serde_json::Value) -> Option<vizier_rules::Program> {
        let ast: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = super::super::super::bindings::Scope {
            resolution: super::super::super::bindings::Resolution::Triggered,
            source_event: true,
            bindings: super::super::super::bindings::Bindings::with_source(),
            ..Default::default()
        };
        super::super::super::body::lower_program(&mut Lowering::default(), &mut scope, &ast)
            .ok()?;
        Some(
            scope
                .emitter
                .finish(vizier_rules::ProgramKind::TriggerResolution),
        )
    }

    #[test]
    fn continuous_payment_checks_receipt_and_contribution() {
        assert!(lower(body()).is_some());
        for (path, value) in [
            ("/instructions/1/args/condition/args", serde_json::json!(1)),
            (
                "/instructions/1/args/otherwise/instructions/0/args/operation/args/changes/0/args/kind",
                serde_json::json!("Flying"),
            ),
            (
                "/instructions/1/args/otherwise/instructions/0/args/operation/args/evaluation",
                serde_json::json!("LiveObjects"),
            ),
        ] {
            let mut input = body();
            *input.pointer_mut(path).unwrap() = value;
            assert!(lower(input).is_none(), "accepted {path}");
        }
        // A cost without "may" is paid with no offer that can be declined.
        let mut input = body();
        *input
            .pointer_mut("/instructions/0/args/operation/args/optional")
            .unwrap() = serde_json::json!(false);
        let program = lower(input).expect("a mandatory payment");
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::PayCost { cost, .. } if cost.mandatory
        )));
    }

    #[test]
    fn spitting_slug_normal_catalog_has_both_payment_outcomes() {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"77af5e31-ac4d-4112-9138-e12abb5ce144", "name":"Spitting Slug",
            "layout":"normal", "mana_cost":"{1}{G}{G}", "type_line":"Creature — Slug",
            "power":"2", "toughness":"4", "keywords":[],
            "oracle_text":"Whenever this creature blocks or becomes blocked, you may pay {1}{G}. If you do, this creature gains first strike until end of turn. Otherwise, each creature blocking or blocked by this creature gains first strike until end of turn."
        })).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let ability = &card.abilities[0];
        let payment = ability
            .spec
            .trigger
            .as_ref()
            .unwrap()
            .resolution_payment
            .as_ref()
            .unwrap();
        assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
        assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
        assert!(
            matches!(&payment.cost, crate::ResolutionPaymentCostSpec::Fixed(cost)
            if cost.symbols == [crate::ManaSymbol::Generic(1), crate::ManaSymbol::Kind(crate::ManaKind::Green)])
        );
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                ..
            }
        )));
        let alternate = ability.payment_alternate_program.as_ref().unwrap();
        assert!(alternate.operations.iter().any(|op| matches!(op,
            Operation::ConstInt { value, .. } if *value == ObjectRelationKind::CombatOpponent.runtime_tag())));
        assert!(alternate.operations.iter().any(|op| matches!(
            op,
            Operation::Select {
                selector: SelectorKind::RelatedObjectsOfObject,
                ..
            }
        )));
        assert!(
            alternate
                .operations
                .iter()
                .any(|op| matches!(op, Operation::ForEach { .. }))
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        assert!(catalog.id_for_name("Spitting Slug").is_some());
        let linked_ability = &catalog.abilities[0];
        let paid = catalog
            .program(linked_ability.programs.resolution.unwrap())
            .unwrap();
        let alternate_id = linked_ability
            .resolution_payment
            .as_ref()
            .unwrap()
            .alternate_program
            .unwrap();
        let declined = catalog.program(alternate_id).unwrap();
        assert!(paid.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                ..
            }
        )));
        assert!(declined.operations.iter().any(|op| matches!(
            op,
            Operation::Select {
                selector: SelectorKind::RelatedObjectsOfObject,
                ..
            }
        )));
    }
}

#[path = "spent_x_payment.rs"]
mod spent_x_payment;
pub(in crate::oracle_node) use spent_x_payment::spent_x_instruction;
