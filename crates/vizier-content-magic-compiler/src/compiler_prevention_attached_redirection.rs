#[allow(
    clippy::wildcard_imports,
    reason = "this private prevention shard shares IR vocabulary with its parent"
)]
use super::*;

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    if !matches!(
        effect,
        EffectSpec::Primitive(crate::EffectPrimitive::ReplaceDamage {
            amount: DamageReplacementAmount::Next(NumberExpr::Constant(1)),
            recipient: EffectRecipient::AttachedObject,
            source: DamageSourceSpec::Any,
            outcome: DamageReplacementOutcome::RedirectToTarget,
        })
    ) {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::RedirectAttachedDamageToTarget),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::RedirectAttachedDamageToTarget,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn ward_of_piety_redirects_attached_damage_to_any_target() {
        let source = r#"{"oracle_id":"0fe4767b-2023-49fc-bc93-b73b43f70b76","name":"Ward of Piety","layout":"normal","mana_cost":"{1}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\n{1}{W}: The next 1 damage that would be dealt to enchanted creature this turn is dealt to any target instead."}"#;
        let compiled = crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
            .expect("attached damage redirection");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
            .expect("redirection activation");
        assert_eq!(
            ability.mechanic_id,
            "damage.redirection.attached_damage_to_any_target"
        );
        assert!(
            matches!(ability.spec.targets.as_slice(), [target] if target.predicate == TargetSpecPredicate::Any)
        );
        assert!(matches!(
            ability.spec.effects.as_slice(),
            [EffectSpec::Primitive(
                crate::EffectPrimitive::ReplaceDamage {
                    outcome: DamageReplacementOutcome::RedirectToTarget,
                    ..
                }
            )]
        ));
        let program = &ability.program;
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::RedirectAttachedDamageToTarget,
                continuation_slot: None,
                ..
            }
        )));
    }
}
