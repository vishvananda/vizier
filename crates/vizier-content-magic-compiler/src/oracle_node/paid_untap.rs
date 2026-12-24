//! Resolution-time selection and payment, and its selected-object receipt.
use super::super::{
    activation,
    bindings::{EventPlayer, Extent, Resolution, Scope},
    context::{Lowered, Lowering, NodeCapability},
    vocabulary,
};
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, ValueType,
};

pub(super) fn choose(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    result: u32,
) -> Lowered<()> {
    let ir::Operation::ChooseAndPay {
        actor,
        objects,
        cost,
    } = operation
    else {
        unreachable!()
    };
    let refuse = |lowering: &mut Lowering, gap| {
        lowering.refuse("Operation", operation, NodeCapability::Engine(gap))
    };
    // The engine offers this payment before the program starts and suppresses
    // the complete program on decline. It cannot move across another effect.
    if scope.resolution != Resolution::Triggered
        || scope.extent != Extent::Step
        || !scope.emitter.body_is_empty()
        || scope.payment.is_some()
        || !scope.selections.is_empty()
        || !matches!(scope.event_player, EventPlayer::TurnPlayer)
        || !matches!(actor, ir::PlayerSet::One(ir::PlayerRef::EventSubject))
    {
        return Err(refuse(
            lowering,
            "an untap payment outside the first step of a trigger",
        ));
    }
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects
    else {
        return Err(refuse(lowering, "an untap payment of these objects"));
    };
    let mut selection = crate::ability_spec::ResolutionPermanentSelectionSpec {
        permanent_types: Vec::new(),
        required_subtypes: Vec::new(),
        color: None,
        tapped: None,
        excluded_keywords: Vec::new(),
        controller: None,
        creator: None,
        object: None,
    };
    for filter in filters {
        if let ir::ObjectFilter::CardType(kind) = filter
            && selection.permanent_types.is_empty()
        {
            selection.permanent_types.push(
                vocabulary::permanent_type(kind)
                    .ok_or_else(|| refuse(lowering, "an untap payment of this card type"))?,
            );
        } else if let ir::ObjectFilter::Color(color) = filter
            && selection.color.is_none()
        {
            selection.color = Some(
                vocabulary::color(lowering, color)?
                    .ok_or_else(|| refuse(lowering, "an untap payment of this color"))?,
            );
        } else if matches!(filter, ir::ObjectFilter::Tapped) && selection.tapped.is_none() {
            selection.tapped = Some(true);
        } else if matches!(
            filter,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::EventSubject))
        ) && selection.controller.is_none()
        {
            selection.controller = Some(crate::TriggerPlayer::ActivePlayer);
        } else if let ir::ObjectFilter::Not(inner) = filter
            && selection.excluded_keywords.is_empty()
            && matches!(
                inner.as_ref(),
                ir::ObjectFilter::HasKeyword(ir::Keyword::Flying)
            )
        {
            selection
                .excluded_keywords
                .push(crate::GrantedKeyword::Flying);
        } else {
            return Err(refuse(
                lowering,
                "an untap payment of objects with this description",
            ));
        }
    }
    if selection.permanent_types.is_empty() || selection.controller.is_none() {
        return Err(refuse(lowering, "an untap payment from this domain"));
    }
    let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice() else {
        return Err(refuse(lowering, "an untap payment with this cost"));
    };
    let mut lowered = Vec::new();
    for symbol in symbols {
        if !matches!(
            symbol,
            ir::ManaSymbol::Generic(1..) | ir::ManaSymbol::Color(..)
        ) {
            return Err(refuse(lowering, "an untap payment with this cost"));
        }
        lowered.extend(activation::lower_symbol(lowering, symbol)?);
    }
    if lowered.is_empty() {
        return Err(refuse(lowering, "an untap payment with this cost"));
    }
    let set = scope.emitter.parameter(ValueType::ObjectSet);
    scope
        .selections
        .insert(result, (set, MAXIMUM_BOUNDED_ITEMS));
    scope.payment = Some(crate::ResolutionPaymentSpec {
        cost: crate::ResolutionPaymentCostSpec::PerSelectedPermanent {
            cost: crate::ManaCostExpr { symbols: lowered },
            selection,
        },
        payer: crate::TriggerPlayer::ActivePlayer,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    Ok(())
}

/// Consume the unambiguous selection produced by the immediately preceding
/// payment. The host supplies exactly that paid selection as the parameter.
pub(super) fn set_tapped(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::SetTapped { objects, tapped } = operation else {
        unreachable!()
    };
    let selected = matches!(objects, ir::ObjectSet::Zone { scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield), kind: ir::ObjectKind::Permanent, filter: ir::ObjectFilter::InSet(inner) } if matches!(inner.as_ref(), ir::ObjectSet::Earlier { what: ir::EarlierObjects::Selected, by: None }));
    if !selected
        || !scope.final_step
        || scope.selections.len() != 1
        || !matches!(
            scope.payment.as_ref().map(|p| &p.cost),
            Some(crate::ResolutionPaymentCostSpec::PerSelectedPermanent { .. })
        )
    {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Binding("paid selection"),
        ));
    }
    let (_, (set, maximum)) = scope.selections.pop_first().expect("one selection");
    let state = scope.emitter.register(ValueType::Bool);
    let item = scope.emitter.register(ValueType::Object);
    let target = scope.emitter.register(ValueType::Target);
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::SetObjectTapped));
    scope.emitter.push(Operation::ConstBool {
        out: state,
        value: *tapped,
    });
    scope.emitter.push(Operation::ForEach {
        collection: set,
        item,
        maximum,
        authority: IterationAuthority::FiniteCollection,
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: item,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: vec![target, state],
                continuation_slot: None,
                item_bound: 1,
            },
        ],
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use vizier_rules::{Operation as Executable, ProgramKind};

    fn program(cost: &Value, filter: &Value) -> ir::Program {
        serde_json::from_value(json!({"instructions": [
            {"kind":"Effect", "args":{"result":u32::MAX,"operation":{"kind":"ChooseAndPay","args":{
                "actor":{"kind":"One","args":{"kind":"EventSubject"}},
                "cost":{"parts":[{"Mana":[cost]}]},
                "objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[
                    {"kind":"CardType","args":"Creature"}, filter,
                    {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"EventSubject"}}}, {"kind":"Tapped"}
                ]}}}
            }}}},
            {"kind":"Effect","args":{"result":u32::MAX - 1,"operation":{"kind":"SetTapped","args":{
                "objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"InSet","args":{"kind":"Earlier","args":{"what":"Selected","by":null}}}}}, "tapped":false
            }}}}
        ]})).unwrap()
    }

    fn scope() -> Scope {
        Scope {
            resolution: Resolution::Triggered,
            event_player: EventPlayer::TurnPlayer,
            ..Scope::default()
        }
    }

    #[test]
    fn paid_untap_selection_and_payment_are_bound_to_program() {
        for (cost, filter) in [
            (json!({"Generic":4}), json!({"kind":"Color","args":"Blue"})),
            (
                json!({"Generic":2}),
                json!({"kind":"Not","args":{"kind":"HasKeyword","args":{"kind":"Flying"}}}),
            ),
            (
                json!({"Color":"Blue"}),
                json!({"kind":"Color","args":"Blue"}),
            ),
        ] {
            let mut scope = scope();
            let mut lowering = Lowering::default();
            let source = program(&cost, &filter);
            let ir::Instruction::Effect { result, operation } = &source.instructions[0] else {
                panic!("missing payment")
            };
            scope.extent = Extent::Step;
            choose(&mut lowering, &mut scope, operation, result.0).unwrap();
            scope.final_step = true;
            let ir::Instruction::Effect { operation, .. } = &source.instructions[1] else {
                panic!("missing consumer")
            };
            set_tapped(&mut lowering, &mut scope, operation).unwrap();
            let payment = scope.payment.as_ref().unwrap();
            assert_eq!(payment.payer, crate::TriggerPlayer::ActivePlayer);
            assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
            let crate::ResolutionPaymentCostSpec::PerSelectedPermanent { selection, cost } =
                &payment.cost
            else {
                panic!("wrong payment")
            };
            assert_eq!(
                selection.controller,
                Some(crate::TriggerPlayer::ActivePlayer)
            );
            assert_eq!(selection.tapped, Some(true));
            assert_eq!(
                selection.permanent_types,
                vec![crate::PermanentType::Creature]
            );
            assert_eq!(cost.symbols.len(), 1);
            let program = scope.emitter.finish(ProgramKind::TriggerResolution);
            let [set] = program.parameters.as_slice() else {
                panic!("{:?}", program.parameters)
            };
            assert!(
                matches!(program.operations.as_slice(), [Executable::ConstBool { value:false, .. }, Executable::ForEach { collection, operations, .. }, Executable::Return] if collection == set && matches!(operations.as_slice(), [Executable::AsTarget { out, .. }, Executable::ApplyAction { kind: ActionKind::SetObjectTapped, inputs, .. }] if inputs.first() == Some(out)))
            );
        }
    }

    #[test]
    fn paid_untap_refuses_unbound_payer_and_selection() {
        let base = program(
            &json!({"Generic":4}),
            &json!({"kind":"Color","args":"Blue"}),
        );
        let mut wrong_frame = scope();
        wrong_frame.event_player = EventPlayer::Available;
        assert!(
            super::super::lower_program(&mut Lowering::default(), &mut wrong_frame, &base).is_err()
        );
        let mut wrong_actor = base.clone();
        if let ir::Instruction::Effect {
            operation: ir::Operation::ChooseAndPay { actor, .. },
            ..
        } = &mut wrong_actor.instructions[0]
        {
            *actor = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
        } else {
            panic!()
        }
        assert!(
            super::super::lower_program(&mut Lowering::default(), &mut scope(), &wrong_actor)
                .is_err()
        );
        let mut missing = base.clone();
        missing.instructions.pop();
        assert!(
            super::super::lower_program(&mut Lowering::default(), &mut scope(), &missing).is_err()
        );
        let mut extra = base.clone();
        extra.instructions.push(base.instructions[1].clone());
        assert!(
            super::super::lower_program(&mut Lowering::default(), &mut scope(), &extra).is_err()
        );
        let mut unrelated = base.clone();
        if let ir::Instruction::Effect {
            operation: ir::Operation::SetTapped { objects, .. },
            ..
        } = &mut unrelated.instructions[1]
        {
            *objects = ir::ObjectSet::One(ir::ObjectRef::Source);
        } else {
            panic!()
        }
        assert!(
            super::super::lower_program(&mut Lowering::default(), &mut scope(), &unrelated)
                .is_err()
        );
    }
    #[test]
    fn paid_untap_printed_upkeep_compiles_to_node_payment() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for text in [
            "At the beginning of each player's upkeep, that player may choose any number of tapped blue creatures they control and pay {4} for each creature chosen this way. If the player does, untap those creatures.",
            "At the beginning of each player's upkeep, that player may choose any number of tapped creatures without flying they control and pay {2} for each creature chosen this way. If the player does, untap those creatures.",
            "At the beginning of each player's upkeep, that player may choose any number of tapped blue creatures they control and pay {U} for each creature chosen this way. If the player does, untap those creatures.",
        ] {
            let source = super::super::super::tests::probe_source("Enchantment", text);
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(
                path,
                super::super::super::CompilePath::Node,
                "{text}: {result:?}"
            );
            let card = result.unwrap();
            let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
            assert_eq!(trigger.step, Some(crate::TriggerStep::Upkeep));
            let payment = trigger.resolution_payment.as_ref().unwrap();
            assert_eq!(payment.payer, crate::TriggerPlayer::ActivePlayer);
            assert!(matches!(
                &payment.cost,
                crate::ResolutionPaymentCostSpec::PerSelectedPermanent { .. }
            ));
        }
    }
    #[test]
    fn paid_untap_refuses_non_upkeep_turn_boundary() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = super::super::super::tests::probe_source(
            "Enchantment",
            "At the beginning of each player's end step, that player may choose any number of tapped blue creatures they control and pay {4} for each creature chosen this way. If the player does, untap those creatures.",
        );
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert!(result.is_err(), "{path:?}");
    }
}
