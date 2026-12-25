//! A damage proposal may have riders restricted to its creature recipient.
use super::{
    ActionKind, Capability, Lowered, Lowering, Operation, QueryKind, Register, Scope, ValueType,
    branch, ir,
};

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Option<Lowered<()>> {
    // A mixed recipient can be narrowed to its object alternative.
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::RecipientObject { slot, index },
        filter: ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature),
    } = condition
    else {
        return None;
    };
    if otherwise.instructions.is_empty()
        && let Some(binding) = scope.bindings.target(slot.0, *index)
        && binding.register.value_type == ValueType::Target
    {
        return Some(guarded(
            lowering,
            scope,
            (slot.0, *index, binding.register),
            then,
        ));
    }
    None
}

/// Run `then` when the target that the damage was dealt to is a creature. A
/// player recipient and a noncreature permanent skip it. The deployed
/// resolution planner needs the two turn-long riders before the last damage
/// proposal; every other instruction runs where it is printed.
fn guarded(
    lowering: &mut Lowering,
    scope: &mut Scope,
    recipient: (u16, u16, Register),
    then: &ir::Program,
) -> Lowered<()> {
    let target = recipient.2;
    let outer = scope.creature_recipient.replace(recipient);
    let operations = branch(lowering, scope, "then", then);
    scope.creature_recipient = outer;
    let operations = operations?;
    let damage = if scope.final_step && riders_only(&operations, target) {
        scope.emitter.take_single_damage(target)
    } else {
        None
    };
    let types = scope
        .emitter
        .constant(i64::from(crate::PermanentType::Creature.runtime_bit()));
    let colors = scope.emitter.constant(0);
    let guard = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: guard,
        kind: QueryKind::TargetMatchesCharacteristics,
        inputs: vec![target, types, colors],
    });
    scope.emitter.push(Operation::If {
        condition: guard,
        then_operations: operations,
        else_operations: Vec::new(),
    });
    if let Some(damage) = damage {
        scope.emitter.push(damage);
    }
    Ok(())
}

/// Whether the branch only makes "can't be regenerated this turn" and "if it
/// would die this turn, exile it instead" for the damaged target.
fn riders_only(operations: &[Operation], target: Register) -> bool {
    let until_end = |duration: Option<&Register>| {
        duration.is_some_and(|duration| {
            operations.iter().any(|op| {
                matches!(op, Operation::ConstDuration { out, value: vizier_rules::DurationKind::UntilEndOfTurn }
                    if out == duration)
            })
        })
    };
    let mut actions = 0;
    for operation in operations {
        if let Operation::ApplyAction {
            kind,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        } = operation
        {
            let rider = if *kind == ActionKind::CreateRuleEffect {
                inputs.len() == 3
                    && inputs[1] == target
                    && operations.iter().any(|op| {
                        matches!(op, Operation::ConstCapturedRule {
                            out, value: vizier_rules::CapturedRuleKind::CantRegenerate
                        } if *out == inputs[0])
                    })
            } else {
                *kind == ActionKind::CreateDyingCreatureExileReplacement
                    && inputs.len() == 2
                    && inputs[0] == target
            };
            if !rider || !until_end(inputs.last()) {
                return false;
            }
            actions += 1;
        } else if !matches!(
            operation,
            Operation::ConstDuration { .. } | Operation::ConstCapturedRule { .. }
        ) {
            return false;
        }
    }
    actions > 0
}

#[cfg(test)]
mod recipient_rider_tests {
    use super::super::{ProposalKind, Resolution, lower_if};
    use super::*;

    fn scope() -> Scope {
        let mut scope = Scope {
            resolution: Resolution::Spell,
            final_step: true,
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(0, 0, target, false);
        scope.emitter.push(Operation::ValidateTarget {
            target,
            target_spec: 1,
        });
        scope.emitter.begin_body();
        let amount = scope.emitter.parameter(ValueType::Int);
        scope.emitter.require(Capability::DamageProposal);
        scope.emitter.push(Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: vec![target, amount],
        });
        scope
    }

    #[test]
    fn recipient_rider_requires_same_object_and_end_of_turn() {
        let condition: ir::Condition =
            serde_json::from_value(serde_json::json!({"kind":"ObjectMatches","args":{
                "object":{"kind":"RecipientObject","args":{"slot":0,"index":0}},
                "filter":{"kind":"CardType","args":"Creature"}
            }}))
            .unwrap();
        let mut payload = serde_json::json!({"instructions":[{"kind":"Effect","args":{
            "result":4_294_967_294_u32,"operation":{"kind":"CreateContinuousEffect","args":{
                "source":{"kind":"Source"},"affected":{"Objects":{"kind":"One","args":{"kind":"RecipientObject","args":{"slot":0,"index":0}}}},
                "changes":[{"kind":"Rule","args":{"Prohibit":"Regenerate"}}],"duration":"EndOfTurn","evaluation":"LiveObjects"
            }}
        }}]});
        let empty: ir::Program =
            serde_json::from_value(serde_json::json!({"instructions":[]})).unwrap();
        let valid: ir::Program = serde_json::from_value(payload.clone()).unwrap();
        assert!(
            lower_if(
                &mut Lowering::default(),
                &mut scope(),
                &condition,
                &valid,
                &empty
            )
            .is_ok()
        );
        payload["instructions"][0]["args"]["operation"]["args"]["affected"]["Objects"]["args"]["args"]
            ["index"] = serde_json::json!(1);
        let wrong: ir::Program = serde_json::from_value(payload.clone()).unwrap();
        assert!(
            lower_if(
                &mut Lowering::default(),
                &mut scope(),
                &condition,
                &wrong,
                &empty
            )
            .is_err()
        );
        payload["instructions"][0]["args"]["operation"]["args"]["affected"]["Objects"]["args"]["args"]
            ["index"] = serde_json::json!(0);
        // Only the turn-long riders move before the damage proposal. Another
        // duration is an ordinary instruction after it.
        payload["instructions"][0]["args"]["operation"]["args"]["duration"] =
            serde_json::json!("EndOfCombat");
        let after: ir::Program = serde_json::from_value(payload).unwrap();
        let mut scope = scope();
        assert!(
            lower_if(
                &mut Lowering::default(),
                &mut scope,
                &condition,
                &after,
                &empty
            )
            .is_ok()
        );
        let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
        assert!(matches!(
            program.operations.as_slice(),
            [
                ..,
                Operation::ProposeEvent { .. },
                Operation::ConstInt { .. },
                Operation::ConstInt { .. },
                Operation::Query { .. },
                Operation::If { .. },
                Operation::Return
            ]
        ));
    }
}
