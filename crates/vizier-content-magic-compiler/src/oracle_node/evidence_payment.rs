//! A fixed evidence cost paid as a trigger resolves (CR 118.12, 701.59).
//! The payer chooses the evidence once, including when another part already
//! identifies a card. That part binds its own receipt, never the evidence.

use super::{Lowered, Lowering, NodeCapability, Payment, Scope, ValueType, ir, paid, payment_cost};
use vizier_rules::RegionKind;

fn threshold(part: &ir::CostPart) -> Option<&ir::Expr> {
    if let ir::CostPart::Keyword {
        action: ir::CostKeyword::CollectEvidence,
        amount: Some(amount),
    } = part
    {
        return Some(amount);
    }
    // A keyword instruction inside a compound cost has an explicit actor.
    let ir::CostPart::PlayerAction {
        player: ir::PlayerRef::AbilityController,
        body,
    } = part
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Keyword {
                    actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    action: ir::KeywordAction::CollectEvidence { amount },
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    Some(amount)
}

fn exile_arrival(scope: &Scope, part: &ir::CostPart) -> bool {
    let ir::CostPart::Move {
        selections,
        destination:
            ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival,
            },
    } = part
    else {
        return false;
    };
    arrival.counters.is_empty()
        && arrival.states.is_empty()
        && matches!(selections.as_slice(), [ir::CostObjectSelection { objects, choose: None }]
            if payment_cost::arrived(scope, objects) == Some(RegionKind::Graveyard))
}

pub(in crate::oracle_node::flow) fn evidence(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
) -> Option<Lowered<()>> {
    let (part, prefix) = pair.cost.parts.split_last()?;
    let amount = threshold(part)?;
    let exile_event_card = matches!(prefix, [part] if exile_arrival(scope, part));
    if !(prefix.is_empty() || exile_event_card)
        || !matches!(pair.player, ir::PlayerRef::AbilityController)
        || !pair.optional
        || pair.negated
        || !pair.otherwise.instructions.is_empty()
        || scope.resolution != crate::oracle_node::bindings::Resolution::Triggered
        || !scope.emitter.body_is_empty()
        || scope.payment.is_some()
        || scope.number_choice.is_some()
        || scope.scheduled.is_some()
        || scope.bindings.announces()
    {
        return None;
    }
    let ir::Expr::Constant(n) = amount else {
        return Some(Err(lowering.refuse(
            "Expr",
            amount,
            NodeCapability::Engine("dynamic evidence threshold"),
        )));
    };
    let Some(minimum_mana_value) = u16::try_from(*n).ok().filter(|n| *n > 0) else {
        return Some(Err(lowering.refuse(
            "Expr",
            amount,
            NodeCapability::Slot("evidence threshold"),
        )));
    };
    if exile_event_card {
        scope.arrival_paid = true;
        let set = scope.emitter.parameter(ValueType::ObjectSet);
        scope.paid.insert(
            (pair.receipt, 0),
            paid::Paid {
                before: Err("predecessor of a resolution payment"),
                after: Ok(paid::Side {
                    set,
                    facts: paid::Facts::Cards,
                }),
                one: true,
                exiled: true,
                entered: false,
            },
        );
    }
    let result = super::super::payment_effect(lowering, scope, operation, pair.then, false, false);
    if exile_event_card {
        scope.paid.remove(&(pair.receipt, 0));
    }
    Some(result.map(|()| {
        scope.payment = Some(crate::ResolutionPaymentSpec {
            cost: crate::ResolutionPaymentCostSpec::CollectEvidence {
                exile_event_card,
                minimum_mana_value,
                reflexive: None,
            },
            payer: crate::TriggerPlayer::AbilityController,
            effect_on: crate::ResolutionPaymentOutcome::Paid,
            repetition: crate::ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: Vec::new(),
        });
        scope.keyword_actions.insert("Collect evidence");
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::bindings::{Bindings, Resolution};
    use serde_json::{Value, json};

    fn payment_program() -> Value {
        let player = json!({"kind": "AbilityController"});
        let one = json!({"kind":"One","args":player});
        let event = json!({"kind":"One","args":{"kind":"EventDestination"}});
        let grave = json!({"kind":"InZone","args":{"objects":event,"zone":"Graveyard"}});
        let paid = json!({"kind":"CostObjects","args":{
            "component":[0],"payment":{"Resolution":3},"phase":"After","view":"Performed"
        }});
        let card =
            |set| json!({"kind":"One","args":{"kind":"Query","args":{"index":0,"objects":set}}});
        let exile = json!({"Move":{
            "selections":[{"objects":card(grave),"choose":null}],
            "destination":{"Exile":{"arrival":{"counters":[],"states":[]},"visibility":"FaceUp"}}
        }});
        let collect = json!({"PlayerAction":{"player":player,"body":{"instructions":[
            {"kind":"Effect","args":{"result":17,"operation":{"kind":"Keyword","args":{
                "action":{"CollectEvidence":{"amount":{"kind":"Constant","args":7}}},"actor":one
            }}}}
        ]}}});
        let consequence = json!({"kind":"Move","args":{
            "objects":{"kind":"InZone","args":{"objects":card(paid),"zone":"Exile"}},
            "destination":{"Battlefield":{"controller":{"Player":player},"arrival":{
                "controller":null,"tapped":true,"states":[],"counters":[]
            }}},
            "qualifiers":[]
        }});
        json!({"instructions":[
            {"kind":"Effect","args":{"result":3,"operation":{"kind":"PayCost","args":{
                "player":player,"optional":true,"cost":{"parts":[exile,collect]}
            }}}},
            {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":3},
                "then":{"instructions":[{"kind":"Effect","args":{"result":5,"operation":consequence}}]},
                "otherwise":{"instructions":[]}
            }}
        ]})
    }

    fn lower(input: Value) -> bool {
        let program: ir::Program = serde_json::from_value(input).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            bindings: Bindings::with_departed_source(),
            event_successor_zone: Some(crate::AbilityZone::Graveyard),
            ..Scope::default()
        };
        crate::oracle_node::body::lower_program(&mut Lowering::default(), &mut scope, &program)
            .is_ok()
            && scope.arrival_paid
            && matches!(
                scope.payment.map(|payment| payment.cost),
                Some(crate::ResolutionPaymentCostSpec::CollectEvidence {
                    exile_event_card: true,
                    minimum_mana_value: 7,
                    reflexive: None,
                })
            )
    }

    #[test]
    fn compound_payment_requires_the_exact_performed_receipt() {
        let input = payment_program();
        assert!(lower(input.clone()));
        let path = "/instructions/1/args/then/instructions/0/args/operation/args/objects/args/objects/args/args/objects/args";
        for (field, value) in [
            ("component", json!([1])),
            ("phase", json!("Before")),
            ("payment", json!({"Resolution":2})),
            ("view", json!("Inputs")),
        ] {
            let mut changed = input.clone();
            changed.pointer_mut(path).unwrap()[field] = value;
            assert!(!lower(changed), "{field}");
        }
        let mut missing = input;
        missing
            .pointer_mut("/instructions/0/args/operation/args/cost/parts")
            .unwrap()
            .as_array_mut()
            .unwrap()
            .remove(1);
        assert!(!lower(missing));
    }
}
