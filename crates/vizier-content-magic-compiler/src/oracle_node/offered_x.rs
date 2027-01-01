//! "You may pay {X}. If you do, ...": the payer chooses X while paying
//! (rules 107.3f and 118.12). The consequence reads the paid X.
use super::bindings::{EventAmount, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow::{self, Payment};
use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::ValueType;

/// Whether the payment that starts `instructions` leaves X to the payer.
pub(super) fn is_offered(instructions: &[ir::Instruction]) -> bool {
    matches!(instructions.first(),
        Some(ir::Instruction::Effect {
            operation: ir::Operation::PayCost { cost, .. },
            ..
        }) if matches!(cost.parts.as_slice(), [ir::CostPart::ManaWithX { x: None, .. }]))
}

/// `None` when the offered cost does not leave X to the payer.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
    sole: bool,
) -> Option<Lowered<()>> {
    // A bound on X makes the payment an instruction of its own.
    if let Some(result) = super::join_forces::bounded(lowering, scope, operation, pair) {
        return Some(result);
    }
    let [ir::CostPart::ManaWithX { mana, x: None }] = pair.cost.parts.as_slice() else {
        return None;
    };
    // The resolution stage pays X alone and opens the resolution. Another
    // payment is made where it stands.
    let staged = matches!(mana.as_slice(), [ir::ManaSymbol::X])
        && sole
        && scope.resolution == Resolution::Triggered
        && scope.payment.is_none()
        && !scope.final_step
        // That stage takes no announced target. The payment in place does.
        && !scope.bindings.announces();
    // A staged payment takes X from an integer parameter. An observer that
    // stores the player of a hit can supply the damage to that parameter.
    // Pay in the instruction stream instead, so the event player and the
    // amount actually spent have distinct bindings across later choices.
    if !staged
        || (matches!(
            scope.damage_amount,
            EventAmount::Available | EventAmount::Read(_)
        ) && reads_player_and_x(pair))
    {
        return Some(super::join_forces::offered(
            lowering, scope, operation, pair,
        ));
    }
    let gap = if !pair.optional || pair.negated || !pair.otherwise.instructions.is_empty() {
        Some("offered X without an if-you-do consequence")
    } else if !matches!(pair.player, ir::PlayerRef::AbilityController) {
        Some("offered X paid by another player")
    } else if scope.variable_x || scope.bindings.announced_x.is_some() {
        Some("offered X beside an announced X")
    } else {
        None
    };
    Some(match gap {
        Some(gap) => Err(lowering.refuse("Operation", operation, NodeCapability::Slot(gap))),
        None => offer(lowering, scope, operation, pair),
    })
}

/// Keep the ordinary staged validation for an unrelated or missing X.
fn reads_player_and_x(pair: &Payment<'_>) -> bool {
    struct Reads {
        receipt: u32,
        player: bool,
        amount: bool,
    }

    impl Visitor for Reads {
        fn player_ref(&mut self, player: &ir::PlayerRef) -> bool {
            self.player |= matches!(player, ir::PlayerRef::EventSubject);
            true
        }

        fn expr(&mut self, value: &ir::Expr) -> bool {
            self.amount |= matches!(value, ir::Expr::BoundValue(id) if id.0 == self.receipt);
            true
        }
    }

    let mut reads = Reads {
        receipt: pair.receipt,
        player: false,
        amount: false,
    };
    pair.then.walk(&mut reads);
    reads.player && reads.amount
}

fn offer(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
) -> Lowered<()> {
    scope.variable_x = true;
    scope.offered_x = Some(pair.receipt);
    let consequence = flow::payment_effect(lowering, scope, operation, pair.then, false, false);
    scope.variable_x = false;
    scope.offered_x = None;
    consequence?;
    // The resolution binds its variables to the integer parameters in order,
    // so the paid X must be the only one.
    let integers = scope
        .emitter
        .parameters()
        .iter()
        .filter(|parameter| parameter.value_type == ValueType::Int)
        .count();
    if scope.bindings.announced_x.is_none() || integers != 1 {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("offered X consumer"),
        ));
    }
    scope.payment = Some(crate::ResolutionPaymentSpec {
        cost: crate::ResolutionPaymentCostSpec::AnyAmount,
        payer: crate::TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::oracle_node::{CompilePath, tests::probe_source};
    use vizier_rules::{ActionKind, GATHERED_AMOUNT_CAPTURE, Operation, ValueType};

    #[test]
    fn combat_recipient_and_paid_x_have_separate_bindings() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let mut source = probe_source(
            "Creature",
            "Whenever this creature deals combat damage to a player, you may pay {X}. If you do, that player reveals X cards from their hand and you choose one of them. That player discards that card.",
        );
        source.power = Some("2".into());
        source.toughness = Some("2".into());
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{card:?}");
        let card = card.unwrap();
        let program = &card.abilities[0].program;
        let controller = vizier_content_magic::trigger_controller_parameter(program).unwrap();
        let players = program
            .parameters
            .iter()
            .copied()
            .filter(|p| p.value_type == ValueType::Player && *p != controller)
            .collect::<Vec<_>>();
        let [recipient] = players.as_slice() else {
            panic!("expected one damaged player")
        };
        assert!(
            program
                .parameters
                .iter()
                .all(|p| p.value_type != ValueType::Int)
        );
        let mut payment = None;
        let mut paid_x = None;
        let mut choices = Vec::new();
        for op in &program.operations {
            if let Operation::PayCost { out, cost, payer } = op {
                assert!(cost.any && !cost.mandatory && cost.symbols.is_empty());
                assert_eq!(*payer, controller);
                assert!(payment.replace(*out).is_none());
            }
            if let Operation::LoadCapture {
                out,
                capture_tag: GATHERED_AMOUNT_CAPTURE,
            } = op
            {
                paid_x = Some(*out);
            }
            if let Operation::If {
                condition,
                then_operations,
                else_operations,
            } = op
                && Some(*condition) == payment
            {
                assert!(else_operations.is_empty());
                for effect in then_operations {
                    if let Operation::ApplyAction {
                        kind: ActionKind::ObjectSelection,
                        inputs,
                        ..
                    } = effect
                    {
                        choices.push((inputs[0], inputs[2]));
                    }
                }
            }
        }
        assert_eq!(choices.len(), 2);
        assert_eq!(choices[0], (*recipient, paid_x.unwrap()));
        assert_eq!(choices[1].0, controller);
        assert!(vizier_rules::choice_prefix::staged_sequence(program));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
