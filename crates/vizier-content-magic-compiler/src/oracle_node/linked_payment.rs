//! Bind the operands of the deployed linked-exile payment procedure.
use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    Paid(u32),
    Permission(u32),
    Counter,
    Note,
    Complete,
}

/// Consume one instruction at a time. The conditional lowers its branch with
/// the same receipt; no neighboring instructions are inspected.
pub(super) fn instruction(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    let stage = scope.linked_payment;
    if stage.is_none() {
        if scope.extent != Extent::Whole
            || scope.resolution != Resolution::Activated
            || !scope.variable_x
            || scope.bindings.announces()
            || !scope.bindings.has_source()
            || !scope.emitter.program_is_empty()
        {
            return None;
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
            && result.0 != u32::MAX
            && super::cost::exile_nonland_hand(cost)
        {
            scope.linked_payment = Some(Stage::Paid(result.0));
            return Some(Ok(()));
        }
        return None;
    }
    let result = (|| {
        let invalid = |lowering: &mut Lowering| {
            lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("linked exile payment operands"),
            )
        };
        match stage.expect("checked above") {
            Stage::Paid(receipt) => {
                let ir::Instruction::If {
                    condition: ir::Condition::PaymentChosen(id),
                    then,
                    otherwise,
                } = instruction
                else {
                    return Err(invalid(lowering));
                };
                if id.0 != receipt || !otherwise.instructions.is_empty() {
                    return Err(invalid(lowering));
                }
                scope.linked_payment = Some(Stage::Permission(receipt));
                let extent = scope.extent;
                scope.extent = Extent::Branch;
                let lowered = super::body::lower_sequence(lowering, scope, then);
                scope.extent = extent;
                lowered?;
                if scope.linked_payment != Some(Stage::Counter) {
                    return Err(invalid(lowering));
                }
            }
            Stage::Permission(receipt) => {
                let ir::Instruction::Effect { operation, .. } = instruction else {
                    return Err(invalid(lowering));
                };
                if !super::continuous::paid_exile_cast_permission(operation, receipt) {
                    return Err(invalid(lowering));
                }
                scope.linked_payment = Some(Stage::Counter);
            }
            Stage::Counter => {
                let ir::Instruction::Effect { operation, .. } = instruction else {
                    return Err(invalid(lowering));
                };
                if !super::operation::source_charge_counter(operation)
                    || scope.extent != Extent::Whole
                {
                    return Err(invalid(lowering));
                }
                scope.linked_payment = Some(Stage::Note);
            }
            Stage::Note => {
                if !matches!(
                    instruction,
                    ir::Instruction::Effect {
                        operation: ir::Operation::Note(ir::NoteKind::ManaSpent { amount: true }),
                        ..
                    }
                ) || scope.extent != Extent::Whole
                    || !scope.final_step
                {
                    return Err(invalid(lowering));
                }
                if !scope.emitter.install_unbound_sole_program(program()) {
                    return Err(invalid(lowering));
                }
                scope.linked_payment = Some(Stage::Complete);
            }
            Stage::Complete => return Err(invalid(lowering)),
        }
        Ok(())
    })();
    Some(result)
}

fn program() -> vizier_rules::Program {
    use vizier_rules::{
        ActionKind, CONTINUATION_VERSION, Capability, CapturedRuleKind, DurationKind, IR_VERSION,
        Operation, Program, ProgramKind, Register, ValueType,
    };
    let source = Register::new(0, ValueType::Object);
    let chosen = Register::new(1, ValueType::Object);
    let player = Register::new(2, ValueType::Player);
    let x = Register::new(3, ValueType::Int);
    let target = Register::new(4, ValueType::Target);
    let duration = Register::new(5, ValueType::Duration);
    let rule = Register::new(6, ValueType::CapturedRule);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, chosen, player, x],
        captures: vec![],
        required_capabilities: [Capability::CoreAction(ActionKind::CreateRuleEffect)]
            .into_iter()
            .gather(),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: chosen,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::Permanent,
            },
            Operation::ConstCapturedRule {
                out: rule,
                value: CapturedRuleKind::RememberLinkedExilePayment,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateRuleEffect,
                inputs: vec![rule, target, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

/// The runtime captures the activation's mana receipt and source. Other
/// costs or activation contexts cannot use its fixed parameter layout.
pub(super) fn valid_activation(
    activation: &super::activation::NodeActivation,
    body: &super::frame::NodeBody,
) -> bool {
    activation
        .mana_cost
        .as_ref()
        .is_some_and(|cost| matches!(cost.symbols.as_slice(), [crate::ManaSymbol::Variable]))
        && activation.dynamic_mana_cost.is_none()
        && activation.variable_mana_cost_counter.is_none()
        && activation.taps_source
        && !activation.untaps_source
        && activation.source_disposition == crate::ActivationSourceDisposition::None
        && activation.source_counter_cost.is_none()
        && activation.loyalty_cost.is_none()
        && activation.additional_costs.is_empty()
        && activation.authority == crate::ActivationAuthority::Controller
        && activation.zones.is_none()
        && body.targets.is_empty()
        && body.modes.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::CompilePath;
    use vizier_rules::{CapturedRuleKind, Operation};

    const FIRST: &str = "{X}, {T}: You may exile a nonland card from your hand. You may cast that card for as long as it remains exiled. Put a charge counter on this artifact and note the type and amount of mana spent to pay this activation cost. Activate only if there are no charge counters on this artifact.";

    #[test]
    fn linked_exile_payment_compiles_both_abilities_and_catalog() {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"2b7e4e70-53b1-4d4f-bdcc-56c2e15f367a", "name":"Ice Cauldron",
            "layout":"normal", "mana_cost":"{4}", "type_line":"Artifact", "oracle_text":format!("{FIRST}\n{{T}}, Remove a charge counter from this artifact: Add this artifact's last noted type and amount of mana. Spend this mana only to cast the last card exiled with this artifact.")
        }))
        .unwrap();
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
        let ability = &card.abilities[0];
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::ConstCapturedRule {
                value: CapturedRuleKind::RememberLinkedExilePayment,
                ..
            }
        )));
        assert_eq!(
            ability.spec.activation.as_ref().unwrap().resolution_objects,
            vec![crate::ResolutionObjectSpec::Source]
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let program = catalog
            .program(catalog.abilities[0].programs.resolution.unwrap())
            .unwrap();
        assert_eq!(
            program
                .parameters
                .iter()
                .map(|p| p.value_type)
                .collect::<Vec<_>>(),
            [
                vizier_rules::ValueType::Object,
                vizier_rules::ValueType::Object,
                vizier_rules::ValueType::Player,
                vizier_rules::ValueType::Int
            ]
        );
        assert!(matches!(program.operations.as_slice(), [
            Operation::AsTarget { out: target, input },
            Operation::ConstDuration { out: duration, value: vizier_rules::DurationKind::Permanent },
            Operation::ConstCapturedRule { out: rule, value: CapturedRuleKind::RememberLinkedExilePayment },
            Operation::ApplyAction { kind: vizier_rules::ActionKind::CreateRuleEffect, inputs, continuation_slot: None, item_bound: 1 },
            Operation::Return,
        ] if *input == program.parameters[1] && inputs.as_slice() == [*rule, *target, *duration]));
    }

    #[test]
    fn linked_exile_payment_refuses_wrong_receipts_and_permission() {
        let mut ability:serde_json::Value=serde_json::from_str(r#"{"kind":"Activated","args":{
            "announcement":{"modes":null,"targets":[]},
            "cost":{"parts":[{"Mana":["X"]},"TapSymbol"]},
            "limits":{"activators":null,"condition":null,"keyword":null,"modifiers":[],"once":false,"once_each_turn":false,"sorcery":false},"origin":"Ordinary",
            "body":{"instructions":[
                {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{"optional":true,"player":{"kind":"AbilityController"},"cost":{"parts":[{"Move":{"destination":{"Exile":{"visibility":"FaceUp","arrival":{"counters":[],"states":[]}}},"selections":[{"choose":{"Exactly":{"kind":"Constant","args":1}},"objects":{"kind":"Zone","args":{"kind":"Card","scope":{"Players":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"zone":"Hand"}},"filter":{"kind":"Not","args":{"kind":"CardType","args":"Land"}}}}}]}}]}}}}},
                {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":0},"otherwise":{"instructions":[]},"then":{"instructions":[{"kind":"Effect","args":{"result":4294967295,"operation":{"kind":"CreateContinuousEffect","args":{"source":{"kind":"Source"},"affected":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}},"changes":[{"kind":"PlayerRule","args":{"PlayPermission":{"action":"CastSpell","cards":{"kind":"One","args":{"kind":"Query","args":{"index":0,"objects":{"kind":"CostObjects","args":{"payment":{"Resolution":0},"component":[0],"view":"Performed","phase":"After"}}}}},"origins":["Exile"],"filter":{"kind":"Any"},"terms":null,"cast_effects":null,"counter_payment":null}}}],"duration":{"WhileExiled":{"kind":"Query","args":{"index":0,"objects":{"kind":"CostObjects","args":{"payment":{"Resolution":0},"component":[0],"view":"Performed","phase":"After"}}}}},"evaluation":"LiveObjects"}}}}]}}},
                {"kind":"Effect","args":{"result":4294967294,"operation":{"kind":"PutCounters","args":{"placements":[{"amount":{"kind":"Constant","args":1},"kind":{"Named":"ChargeCounter"},"recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Source"}}},"selection":null}]}}}},
                {"kind":"Effect","args":{"result":4294967293,"operation":{"kind":"Note","args":{"ManaSpent":{"amount":true}}}}}
            ]}
        }}"#).unwrap();
        let lower = |value: serde_json::Value| {
            let node: ir::Ability = serde_json::from_value(value).unwrap();
            super::super::frame::lower_ability(&mut Lowering::default(), &node)
        };
        assert!(lower(ability.clone()).is_ok());
        ability["args"]["body"]["instructions"][1]["args"]["condition"]["args"] = 1.into();
        assert!(lower(ability.clone()).is_err());
        ability["args"]["body"]["instructions"][1]["args"]["condition"]["args"] = 0.into();
        ability["args"]["body"]["instructions"][1]["args"]["then"]["instructions"][0]["args"]["operation"]
            ["args"]["changes"][0]["args"]["PlayPermission"]["origins"] =
            serde_json::json!(["Graveyard"]);
        assert!(lower(ability).is_err());
    }
}
