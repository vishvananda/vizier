//! Bind a repeated region choice one instruction at a time. The deployed
//! continuation owns both the choice/payment cycle and its final movement.
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation, RegionKind, Register, ValueType};

use super::super::bindings::{Extent, Resolution, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::{operation, players, vocabulary};

#[derive(Clone, Copy, Debug)]
pub(in super::super) struct Choice {
    chooser: Register,
    owner: Register,
    origin: RegionKind,
    excluded: PriorChoices,
}

#[derive(Clone, Copy, Debug)]
enum PriorChoices {
    Excluded,
}

#[derive(Clone, Copy, Debug)]
pub(in super::super) struct Payment {
    choice: Choice,
    payer: Register,
    kind: crate::ManaKind,
}

#[derive(Clone, Copy, Debug)]
pub(in super::super) enum State {
    Start,
    Chosen(Choice),
    Paid { payment: Payment, result: u32 },
    Testing(Payment),
    Complete(Payment),
}

pub(in super::super) fn repeat(
    lowering: &mut Lowering,
    scope: &mut Scope,
    program: &ir::Program,
) -> Lowered<()> {
    if scope.in_repeated_choice
        || scope.repeated_choice.is_some()
        || scope.extent != Extent::Step
        || scope.resolution != Resolution::Spell
        || !scope.emitter.body_is_empty()
    {
        return Err(lowering.refuse(
            "Instruction",
            program,
            NodeCapability::Engine("repeat of a process while its result passes a test"),
        ));
    }
    scope.repeated_choice = Some(State::Start);
    scope.in_repeated_choice = true;
    let result = super::lower_sequence(lowering, scope, program);
    scope.in_repeated_choice = false;
    result?;
    if !matches!(scope.repeated_choice, Some(State::Complete(..))) {
        scope.repeated_choice = None;
        return Err(lowering.refuse(
            "Instruction",
            program,
            NodeCapability::Engine("a repeated process without its payment and repeat"),
        ));
    }
    Ok(())
}

pub(in super::super) fn choice(
    lowering: &mut Lowering,
    scope: &mut Scope,
    op: &ir::Operation,
    choosers: &ir::PlayerSet,
    kind: ir::ValueKind,
    terms: &ir::ChoiceTerms,
) -> Lowered<()> {
    let valid_domain = matches!(
        terms.options.as_slice(),
        [ir::Operand::Objects(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                zone: ir::EventZone::Graveyard
            },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        })]
    );
    if !matches!(scope.repeated_choice, Some(State::Start))
        || !matches!(kind, ir::ValueKind::Object)
        || !valid_domain
        || !terms.exactly_one()
        || !terms.except.is_empty()
        || !terms.unchosen
        || terms.secret
        || terms.random
        || terms.ordered
    {
        return Err(lowering.refuse(
            "Operation",
            op,
            NodeCapability::Engine("a repeated choice of this card set or kind of answer"),
        ));
    }
    let chooser = players::lower_single_player(lowering, scope, choosers)?;
    if !scope.bindings.opponent_targets.contains(&chooser) {
        return Err(lowering.refuse(
            "Operation",
            op,
            NodeCapability::Engine("a repeated choice by a player who is not a target opponent"),
        ));
    }
    let owner = scope.controller();
    scope.repeated_choice = Some(State::Chosen(Choice {
        chooser,
        owner,
        origin: RegionKind::Graveyard,
        excluded: PriorChoices::Excluded,
    }));
    Ok(())
}

pub(in super::super) fn flow(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Lowered<()> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("another payment or test inside a repeated choice"),
        )
    };
    if let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::PayCost {
                player: ir::PlayerRef::AbilityController,
                cost,
                optional: true,
            },
    } = instruction
    {
        let Some(State::Chosen(choice)) = scope.repeated_choice else {
            return Err(invalid(lowering));
        };
        let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice() else {
            return Err(invalid(lowering));
        };
        let [ir::ManaSymbol::Color(color)] = symbols.as_slice() else {
            return Err(invalid(lowering));
        };
        let kind = vocabulary::mana_kind(lowering, color)?;
        let payer = scope.controller();
        scope.repeated_choice = Some(State::Paid {
            payment: Payment {
                choice,
                payer,
                kind,
            },
            result: result.0,
        });
        return Ok(());
    }
    if let ir::Instruction::If {
        condition: ir::Condition::PaymentChosen(id),
        then,
        otherwise,
    } = instruction
    {
        let Some(State::Paid { payment, result }) = scope.repeated_choice else {
            return Err(invalid(lowering));
        };
        if id.0 != result || !otherwise.instructions.is_empty() {
            return Err(invalid(lowering));
        }
        scope.repeated_choice = Some(State::Testing(payment));
        super::lower_sequence(lowering, scope, then)?;
        if !matches!(scope.repeated_choice, Some(State::Complete(..))) {
            return Err(invalid(lowering));
        }
        return Ok(());
    }
    Err(invalid(lowering))
}

pub(in super::super) fn again(
    lowering: &mut Lowering,
    scope: &mut Scope,
    op: &ir::Operation,
) -> Lowered<()> {
    if scope.in_repeated_choice
        && let Some(State::Testing(payment)) = scope.repeated_choice
    {
        scope.repeated_choice = Some(State::Complete(payment));
        return Ok(());
    }
    Err(lowering.refuse(
        "Operation",
        op,
        NodeCapability::Engine("a repeat outside the pass of its process"),
    ))
}

pub(in super::super) fn finish(
    lowering: &mut Lowering,
    scope: &mut Scope,
    op: &ir::Operation,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
    qualifiers: &[ir::SelectionConstraint],
) -> Lowered<()> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            op,
            NodeCapability::Engine("another movement of the cards of a repeated choice"),
        )
    };
    let Some(State::Complete(payment)) = scope.repeated_choice.take() else {
        return Err(invalid(lowering));
    };
    if !scope.final_step
        || !qualifiers.is_empty()
        || !matches!(
            objects,
            ir::ObjectSet::One(ir::ObjectRef::Earlier {
                what: ir::EarlierObjects::Selected,
                by: None
            })
        )
        || !matches!(destination, ir::MovementDestination::OwnersHand(arrival) if arrival.counters.is_empty() && arrival.states.is_empty())
    {
        return Err(invalid(lowering));
    }
    let Payment {
        choice,
        payer,
        kind,
    } = payment;
    if payer != choice.owner || !matches!(choice.excluded, PriorChoices::Excluded) {
        return Err(invalid(lowering));
    }
    let controller = choice.owner;
    let graveyard = scope.emitter.register(ValueType::Region);
    let hand = scope.emitter.register(ValueType::Region);
    scope.emitter.push(Operation::ResolveRegion {
        out: graveyard,
        kind: choice.origin,
        owner: Some(controller),
    });
    scope.emitter.push(Operation::ResolveRegion {
        out: hand,
        kind: RegionKind::Hand,
        owner: Some(controller),
    });
    let mana = scope
        .emitter
        .constant(crate::compiler_mana::mana_kind_tag(kind));
    let amount = scope.emitter.constant(1);
    operation::apply(
        scope,
        ActionKind::RepeatedRegionCardChoiceWithOptionalManaPayment,
        vec![choice.chooser, controller, graveyard, hand, mana, amount],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::CompilePath;

    #[test]
    fn repeated_region_choice_normal_program_and_catalog() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for color in ["G", "B"] {
            let text = format!(
                "Target opponent chooses a card in your graveyard. You may pay {{{color}}}. If you do, repeat this process except that opponent can't choose a card already chosen for Node Probe. Then put the last chosen card into your hand."
            );
            let source = crate::oracle_node::tests::probe_source("Sorcery", &text);
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(
                path,
                CompilePath::Node,
                "{:?}",
                compiler.audit_nodes(&source)
            );
            let card = result.unwrap();
            let program = &card.abilities[0].program;
            assert_eq!(program.parameters.len(), 2);
            assert!(program.operations.iter().any(|op| matches!(op, Operation::ApplyAction {
                kind: ActionKind::RepeatedRegionCardChoiceWithOptionalManaPayment,
                inputs, continuation_slot: Some(0), item_bound: MAXIMUM_BOUNDED_ITEMS,
            } if inputs.len() == 6 && inputs[0] == program.parameters[0] && inputs[1] == program.parameters[1])));
            let expected_kind = if color == "G" {
                crate::ManaKind::Green
            } else {
                crate::ManaKind::Black
            };
            assert!(program.operations.iter().any(|op| matches!(op, Operation::ConstInt { value, .. } if *value == crate::compiler_mana::mana_kind_tag(expected_kind))));
            for region in [RegionKind::Graveyard, RegionKind::Hand] {
                assert!(program.operations.iter().any(|op| matches!(op, Operation::ResolveRegion { kind, owner: Some(owner), .. } if *kind == region && *owner == program.parameters[1])));
            }
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        }
    }

    #[test]
    fn repeated_region_choice_refuses_unbound_and_wrong_payment() {
        let mut scope = Scope::default();
        let repeat = ir::Operation::RepeatProcess;
        assert!(again(&mut Lowering::default(), &mut scope, &repeat).is_err());
        scope.in_repeated_choice = true;
        scope.repeated_choice = Some(State::Chosen(Choice {
            chooser: Register::new(0, ValueType::Player),
            owner: Register::new(1, ValueType::Player),
            origin: RegionKind::Graveyard,
            excluded: PriorChoices::Excluded,
        }));
        let payment: ir::Instruction = serde_json::from_value(serde_json::json!({
            "kind":"Effect", "args":{"result":0,"operation":{"kind":"PayCost","args":{
                "player":{"kind":"AbilityController"},"optional":true,
                "cost":{"parts":[{"Mana":[{"Generic":1}]}]}
            }}}
        }))
        .unwrap();
        assert!(flow(&mut Lowering::default(), &mut scope, &payment).is_err());
        scope.repeated_choice = Some(State::Paid {
            payment: Payment {
                choice: Choice {
                    chooser: Register::new(0, ValueType::Player),
                    owner: Register::new(1, ValueType::Player),
                    origin: RegionKind::Graveyard,
                    excluded: PriorChoices::Excluded,
                },
                payer: Register::new(1, ValueType::Player),
                kind: crate::ManaKind::Green,
            },
            result: 4,
        });
        let wrong_test: ir::Instruction = serde_json::from_value(serde_json::json!({
            "kind":"If", "args":{"condition":{"kind":"PaymentChosen","args":5},
            "then":{"instructions":[{"kind":"Effect","args":{"result":1,"operation":{"kind":"RepeatProcess"}}}]},
            "otherwise":{"instructions":[]}}
        })).unwrap();
        assert!(flow(&mut Lowering::default(), &mut scope, &wrong_test).is_err());
    }
}
