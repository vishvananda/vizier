use super::super::context::{Lowered, Lowering, NodeCapability};
use oracle_ir_grammar::model::ir;

/// Bind the result of a mandatory source conversion and consume it only in
/// the following payment test. The tested body lowers its own operations;
/// the emitter checks the deployed procedure's exact executable operands.
pub(super) fn conversion(
    lowering: &mut Lowering,
    scope: &mut super::Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    use super::super::bindings::{Extent, Resolution};

    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("conversion payment receipt"),
        )
    };
    if let Some((receipt, source, player)) = scope.conversion_payment.take() {
        let ir::Instruction::If {
            condition,
            then,
            otherwise,
        } = instruction
        else {
            return Some(Err(invalid(lowering)));
        };
        if !matches!(condition, ir::Condition::PaymentChosen(id) if id.0 == receipt)
            || !otherwise.instructions.is_empty()
            || !scope.final_step
            || !scope.tokens.is_empty()
        {
            return Some(Err(invalid(lowering)));
        }
        let branch = match super::branch(lowering, scope, "then", then) {
            Ok(branch) => branch,
            Err(error) => return Some(Err(error)),
        };
        if scope.tokens.len() != 1 || !scope.emitter.convert_then_token(source, player, &branch) {
            return Some(Err(invalid(lowering)));
        }
        scope.converted_source = None;
        return Some(Ok(()));
    }
    let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::PayCost {
                player: ir::PlayerRef::AbilityController,
                cost,
                optional: false,
            },
    } = instruction
    else {
        return None;
    };
    let [
        ir::CostPart::PlayerAction {
            player: ir::PlayerRef::AbilityController,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                operation @ ir::Operation::Keyword {
                    action: ir::KeywordAction::Convert { .. },
                    ..
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if scope.resolution != Resolution::Triggered
        || scope.extent != Extent::Whole
        || !scope.emitter.body_is_empty()
        || scope.bindings.announces()
        || result.0 == u32::MAX
    {
        return Some(Err(invalid(lowering)));
    }
    if let Err(error) = super::super::operation::lower_operation(lowering, scope, operation) {
        return Some(Err(error));
    }
    let Some(source) = scope.converted_source else {
        return Some(Err(invalid(lowering)));
    };
    let player = scope.controller();
    scope.conversion_payment = Some((result.0, source, player));
    Some(Ok(()))
}

#[cfg(test)]
mod conversion_payment_tests {
    use super::super::super::{NodeAbility, context::Lowering, frame};
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ActionKind, Operation, ProposalKind, QueryKind};

    fn ability() -> serde_json::Value {
        serde_json::from_str(r#"{"kind":"Triggered","args":{
            "announcement":{"modes":null,"targets":[]},
            "event":{"Spell":{"event":"Cast","players":{"kind":"One","args":{"kind":"AbilityController"}},
                "spells":{"kind":"Property","args":{"property":"ManaValue","test":{"kind":"Compare","args":{"comparison":"SameParity","value":{"kind":"Constant","args":1}}}}}}},
            "intervening_if":null,"limits":{"per_turn":null,"total":null},
            "body":{"instructions":[
                {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{
                    "player":{"kind":"AbilityController"},"optional":false,"cost":{"parts":[{"PlayerAction":{
                        "player":{"kind":"AbilityController"},"body":{"instructions":[{"kind":"Effect","args":{
                            "result":4294967295,"operation":{"kind":"Keyword","args":{"actor":{"kind":"One","args":{"kind":"AbilityController"}},"action":{"Convert":{"object":{"kind":"Source"}}}}}
                        }}]}}}]}}}}},
                {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":0},"otherwise":{"instructions":[]},"then":{"instructions":[
                    {"kind":"Effect","args":{"result":4294967294,"operation":{"kind":"CreateTokens","args":{
                        "entry":{"controller":null,"counters":[],"states":[],"tapped":false},
                        "players":{"kind":"One","args":{"kind":"AbilityController"}},
                        "tokens":[{"amount":{"kind":"Constant","args":1},"words":"CreatingEffect","recipe":{"Defined":{
                            "abilities":[{"kind":"Keyword","args":{"kind":"Menace"}},{"kind":"Keyword","args":{"kind":"Deathtouch"}}],
                            "abilities_of":null,"card_types":["Artifact","Creature"],"chosen_color":false,"chosen_creature_type":false,
                            "colors":["Black"],"name":{"Explicit":"Ravage"},"power_toughness":[{"kind":"Constant","args":3},{"kind":"Constant","args":3}],
                            "subtypes":["Robot"],"supertypes":["Legendary"]}}}]
                    }}}}
                ]}}}
            ]}
        }}"#).unwrap()
    }

    #[test]
    fn parity_conversion_payment_binds_success_and_token() {
        let value = ability();
        for odd in [true, false] {
            let mut variant = value.clone();
            variant["args"]["event"]["Spell"]["spells"]["args"]["test"]["args"]["value"]["args"] =
                serde_json::json!(i32::from(odd));
            let parsed: ir::Ability = serde_json::from_value(variant).unwrap();
            let lowered = frame::lower_ability(&mut Lowering::default(), &parsed).unwrap();
            let NodeAbility::Triggered(triggered) = lowered else {
                panic!("trigger")
            };
            assert_eq!(
                triggered.trigger.spec.observation_condition,
                Some(crate::TriggerObservationCondition::SpellManaValueParity { odd })
            );
            assert_eq!(triggered.body.tokens.len(), 1);
            assert_eq!(
                triggered.body.program,
                vizier_content_magic::convert_program::then_token()
            );
        }
    }

    #[test]
    fn conversion_payment_refuses_wrong_receipt_or_token_count() {
        for (path, replacement) in [
            (
                "/args/body/instructions/1/args/condition/args",
                serde_json::json!(1),
            ),
            (
                "/args/body/instructions/1/args/then/instructions/0/args/operation/args/tokens/0/amount/args",
                serde_json::json!(2),
            ),
        ] {
            let mut value = ability();
            *value.pointer_mut(path).unwrap() = replacement;
            let parsed: ir::Ability = serde_json::from_value(value).unwrap();
            assert!(
                frame::lower_ability(&mut Lowering::default(), &parsed).is_err(),
                "{path}"
            );
        }
    }

    fn holds(operations: &[Operation], found: &impl Fn(&Operation) -> bool) -> bool {
        operations.iter().any(|operation| {
            if found(operation) {
                return true;
            }
            if let Operation::ForEach { operations, .. }
            | Operation::Simultaneous { operations, .. } = operation
            {
                return holds(operations, found);
            }
            if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                return holds(then_operations, found) || holds(else_operations, found);
            }
            false
        })
    }

    #[test]
    fn an_optional_conversion_is_offered_only_when_the_source_can_convert() {
        let mut value = ability();
        *value
            .pointer_mut("/args/body/instructions/0/args/operation/args/optional")
            .unwrap() = serde_json::json!(true);
        let parsed: ir::Ability = serde_json::from_value(value).unwrap();
        let lowered = frame::lower_ability(&mut Lowering::default(), &parsed).unwrap();
        let NodeAbility::Triggered(triggered) = lowered else {
            panic!("trigger")
        };
        let program = &triggered.body.program;
        assert_ne!(
            *program,
            vizier_content_magic::convert_program::then_token()
        );
        assert!(holds(&program.operations, &|operation| matches!(
            operation,
            Operation::Query {
                kind: QueryKind::SourceCanTransform,
                ..
            }
        )));
        assert!(holds(&program.operations, &|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::TransformObject,
                ..
            }
        )));
        assert!(holds(&program.operations, &|operation| matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                ..
            }
        )));
        assert_eq!(triggered.body.tokens.len(), 1);
    }
}
