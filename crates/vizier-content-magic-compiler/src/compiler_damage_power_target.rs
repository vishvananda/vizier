use crate::{
    AbilityKind, AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr,
    NumberVariable, TargetSpecPredicate,
};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    let [target_spec] = spec.targets.as_slice() else {
        return None;
    };
    let [
        EffectSpec::Primitive(EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Variable(NumberVariable::Star),
            recipient: EffectRecipient::Target,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Activated
        || target_spec.minimum != 1
        || target_spec.maximum != 1
        || !target_spec.distinct
        || target_spec.predicate != TargetSpecPredicate::AttackingOrBlockingCreature
    {
        return None;
    }

    crate::compiler_damage_source_power::lower(spec)
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn lowers_source_power_damage_to_combat_target_as_a_damage_proposal() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000998","name":"Generic Combat Ability Aura","layout":"normal","mana_cost":"{3}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature has \"{T}: This creature deals damage equal to its power to target attacking or blocking creature.\"","keywords":["Enchant"]}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(source, &ruleset).expect("Aura compiles");
        let program = compiled
            .abilities
            .iter()
            .find_map(|ability| super::lower(&ability.spec))
            .expect("power damage program");
        assert!(
            program.operations.iter().any(|operation| matches!(
                operation,
                vizier_rules::Operation::CheckedSubtractFloorZero { .. }
            )),
            "negative source power cannot become negative damage"
        );
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ProposeEvent { kind: vizier_rules::ProposalKind::Damage, inputs }
                if inputs.len() == 2
        )));
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::ObjectPower,
                ..
            }
        )));
    }
}
