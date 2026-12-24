//! Resolution payments whose actual amount is captured by a new trigger.
//! The gain and payment have different amounts. Existing energy is spendable.
use super::{
    bindings::EnergyCastFact,
    frame::{NodeAbility, NodeBody, NodeTriggered},
    group, trigger,
};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{Program, ProgramKind, ValueType};

enum Stage {
    Start,
    Gained(Program),
    Paid { preparation: Program, receipt: u32 },
    Bound(Box<NodeBody>),
}

pub(super) fn lower(body: &ir::Program) -> Option<NodeBody> {
    let mut stage = Stage::Start;
    for instruction in &body.instructions {
        let ir::Instruction::Effect { operation, result } = instruction else {
            return None;
        };
        stage = match stage {
            Stage::Start => {
                let ir::Operation::Keyword { actor, action } = operation else {
                    return None;
                };
                let EnergyCastFact::Gain(count) =
                    super::keyword_action::energy_cast_fact(actor, action)?
                else {
                    return None;
                };
                Stage::Gained(crate::compiler_triggers::lowering::player_counter_program(
                    crate::CounterKind::Energy,
                    count,
                ))
            }
            Stage::Gained(preparation) => {
                if !optional_positive_energy(operation) || result.0 == u32::MAX {
                    return None;
                }
                Stage::Paid {
                    preparation,
                    receipt: result.0,
                }
            }
            Stage::Paid {
                preparation,
                receipt,
            } => {
                let program = paid_damage(operation, receipt)?;
                Stage::Bound(Box::new(bind(preparation, program)))
            }
            Stage::Bound(_) => return None,
        };
    }
    if let Stage::Bound(node) = stage {
        Some(*node)
    } else {
        None
    }
}

fn optional_positive_energy(operation: &ir::Operation) -> bool {
    // PayAnyAmount permits zero. It cannot establish this minimum.
    matches!(operation,ir::Operation::PayCost{player:ir::PlayerRef::AbilityController,cost,optional:true}
        if matches!(cost.parts.as_slice(),[ir::CostPart::EnergyOneOrMore]))
}

fn paid_damage(operation: &ir::Operation, receipt: u32) -> Option<Program> {
    let ir::Operation::ReflexiveTrigger {
        performed: Some(performed),
        condition: None,
        announcement,
        body,
    } = operation
    else {
        return None;
    };
    if performed.0 != receipt || !announcement.targets.is_empty() || announcement.modes.is_some() {
        return None;
    }
    let [ir::Instruction::Effect { operation, .. }] = body.instructions.as_slice() else {
        return None;
    };
    let ir::Operation::DealDamage {
        source: ir::ObjectRef::Source,
        recipients: ir::Recipients::Objects(objects),
        amount: ir::Expr::Performed(amount),
        preventable: true,
        additional,
        rider: None,
    } = operation
    else {
        return None;
    };
    if amount.0 != receipt || !additional.is_empty() || !other_creatures(objects) {
        return None;
    }
    Some(
        crate::compiler_triggers::entry_other_damage::other_creature_damage(
            &crate::NumberExpr::Variable(crate::NumberVariable::ChosenX),
            crate::AbilityKind::Triggered,
        ),
    )
}

fn other_creatures(objects: &ir::ObjectSet) -> bool {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(parts),
    } = objects
    else {
        return false;
    };
    parts.len()==2 && parts.iter().any(|part|matches!(part,ir::ObjectFilter::CardType(CardType::Creature))) &&
        parts.iter().any(|part|matches!(part,ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(),ir::ObjectFilter::SameObject(ir::ObjectRef::Source))))
}

fn bind(preparation: Program, program: Program) -> NodeBody {
    let spec = trigger::spec(
        crate::TriggerEventKind::Reflexive,
        crate::TriggerSubject::Any,
    );
    let mut event = trigger::NodeTrigger::single(spec.clone(), true);
    event.captures = Some(vec![crate::TriggerCapture::PaidCounterAmount]);
    let mut child = group::NodePart::new(
        NodeAbility::Triggered(Box::new(NodeTriggered {
            trigger: event,
            condition: None,
            body: NodeBody::from_program(program),
            zones: None,
        })),
        "internal.player_counter_damage",
        "internal.player_counter_damage",
    );
    child.role = group::PartRole::Internal;
    let mut emitter = super::emit::Emitter::default();
    emitter.parameter(ValueType::Object);
    let mut body = NodeBody::from_program(emitter.finish(ProgramKind::TriggerResolution));
    body.payment = Some(Box::new(crate::ResolutionPaymentSpec {
        cost: crate::ResolutionPaymentCostSpec::PlayerCounters {
            counter: crate::CounterKind::Energy,
            minimum: 1,
            reflexive: crate::compiler_reflexive::ReflexiveSpec {
                ordinal: 0,
                ability: Box::new(crate::AbilityAst::TriggeredEffects {
                    trigger: Box::new(spec),
                    active_zones: vec![crate::AbilityZone::Battlefield],
                    targets: vec![],
                    effects: vec![],
                    duration: None,
                    mode_choice: None,
                }),
                syntax: "internal.player_counter_damage",
                mechanic: "internal.player_counter_damage",
            },
        },
        payer: crate::TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: vec![],
        alternate_effects: vec![],
    }));
    body.payment_preparation = Some(Box::new(preparation));
    body.scheduled = Some(Box::new(child));
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::{compiled, context::Lowering, frame};

    #[test]
    fn territorial_aetherkite_preserves_the_positive_minimum_on_the_printed_face() {
        use crate::oracle_node::CompilePath;
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let source=serde_json::from_str(r#"{"oracle_id": "4f63d306-cc14-405c-8424-d8990c670c74", "name": "Territorial Aetherkite", "layout": "normal", "mana_cost": "{4}{R}{R}", "type_line": "Creature — Cat Dragon", "oracle_text": "Flying, haste\nWhen this creature enters, you get {E}{E} (two energy counters). Then you may pay one or more {E}. When you do, this creature deals that much damage to each other creature.", "power": "6", "toughness": "5", "keywords": ["Flying", "Haste"]}"#).unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let payment = card
            .abilities
            .iter()
            .find_map(|a| a.spec.resolution_payment.as_ref())
            .unwrap();
        assert!(matches!(
            &payment.cost,
            crate::ResolutionPaymentCostSpec::PlayerCounters {
                counter: crate::CounterKind::Energy,
                minimum: 1,
                ..
            }
        ));
        crate::compile_catalog(
            &rules,
            vec![card],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap();
    }

    // Keep the payment and receipt operands independently mutable for refusal tests.
    fn entry() -> serde_json::Value {
        serde_json::from_str(r#"{"kind":"Triggered","args":{"event":{"ZoneChange":{"objects":{"kind":"SameObject","args":{"kind":"Source"}},"from":null,"to":"Battlefield"}},"intervening_if":null,"limits":{"per_turn":null,"total":null},"announcement":{"targets":[],"modes":null},"body":{"instructions":[{"kind":"Effect","args":{"result":4294967295,"operation":{"kind":"Keyword","args":{"actor":{"kind":"One","args":{"kind":"AbilityController"}},"action":{"GainEnergy":{"amount":{"kind":"Constant","args":2}}}}}}},{"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{"player":{"kind":"AbilityController"},"cost":{"parts":["EnergyOneOrMore"]},"optional":true}}}},{"kind":"Effect","args":{"result":4294967293,"operation":{"kind":"ReflexiveTrigger","args":{"performed":0,"condition":null,"announcement":{"targets":[],"modes":null},"body":{"instructions":[{"kind":"Effect","args":{"result":4294967294,"operation":{"kind":"DealDamage","args":{"source":{"kind":"Source"},"recipients":{"kind":"Objects","args":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},{"kind":"Not","args":{"kind":"SameObject","args":{"kind":"Source"}}}]}}}},"amount":{"kind":"Performed","args":0},"rider":null,"additional":[],"preventable":true}}}}]}}}}}]}}}"#).unwrap()
    }

    #[test]
    fn positive_payment_links_the_actual_amount_to_the_child() {
        let ability: ir::Ability = serde_json::from_value(entry()).unwrap();
        let node = frame::lower_ability(&mut Lowering::default(), &ability).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let pair = compiled::compiled_ability(
            0,
            2,
            1,
            String::new(),
            crate::SourceDisplay { tokens: Vec::new() },
            node,
            &rules,
        )
        .unwrap();
        let [parent, child] = pair.as_slice() else {
            panic!("entry and reflexive trigger")
        };
        let payment = parent.spec.resolution_payment.as_ref().unwrap();
        assert!(
            matches!(&payment.cost,crate::ResolutionPaymentCostSpec::PlayerCounters{counter:crate::CounterKind::Energy, minimum:1,reflexive} if reflexive.ordinal==child.ordinal)
        );
        let preparation = parent.payment_preparation_program.as_ref().unwrap();
        rules.verify(preparation).unwrap();
        assert_eq!(
            vizier_content_magic::player_counter_payment::gain_amount(preparation),
            Some(2)
        );
        assert_eq!(
            child.trigger_captures,
            Some(vec![crate::TriggerCapture::PaidCounterAmount])
        );
        assert_eq!(
            child.program,
            crate::compiler_triggers::entry_other_damage::other_creature_damage(
                &crate::NumberExpr::Variable(crate::NumberVariable::ChosenX),
                crate::AbilityKind::Triggered
            )
        );
    }

    #[test]
    fn refuse_zero_minimum_and_disconnected_receipts() {
        use serde_json::json;
        for (path, value) in [
            (
                "/1/args/operation",
                json!({"kind":"PayAnyAmount","args":{"actor":{"kind":"One","args":{"kind":"AbilityController"}},"resource":"Energy"}}),
            ),
            ("/1/args/operation/args/optional", json!(false)),
            ("/2/args/operation/args/performed", json!(1)),
            (
                "/2/args/operation/args/body/instructions/0/args/operation/args/amount/args",
                json!(1),
            ),
            (
                "/2/args/operation/args/body/instructions/0/args/operation/args/preventable",
                json!(false),
            ),
        ] {
            let mut data = entry();
            let body = &mut data["args"]["body"];
            *body["instructions"].pointer_mut(path).unwrap() = value;
            let program: ir::Program = serde_json::from_value(body.take()).unwrap();
            assert!(lower(&program).is_none(), "{path}");
        }
    }
}
