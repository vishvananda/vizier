#[allow(
    clippy::wildcard_imports,
    reason = "this private prevention shard shares IR vocabulary with its parent"
)]
use super::*;

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    if !matches!(
        effect,
        EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
            amount: DamagePreventionAmount::All,
            subject: DamagePreventionSubject::Recipient(EffectRecipient::Target),
            source: DamageSourceSpec::Chosen { color: None },
            kind: PreventedDamageKind::Any,
            rider: DamagePreventionRider::None,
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
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::PreventChosenSourceDamageToTarget),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::PreventChosenSourceDamageToTarget,
                inputs: vec![target],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn charm_peddler_prevents_damage_from_a_chosen_source() {
        let source = r#"{"oracle_id":"c425fe26-0027-4319-80a9-a053925651cb","name":"Charm Peddler","layout":"normal","mana_cost":"{W}","type_line":"Creature — Human Spellshaper","oracle_text":"{W}, {T}, Discard a card: The next time a source of your choice would deal damage to target creature this turn, prevent that damage.","power":"1","toughness":"1"}"#;
        let compiled = crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
            .expect("activated prevention ability");
        let ability = &compiled.abilities[0];
        assert_eq!(
            ability.mechanic_id,
            "damage.prevention.chosen_source_target"
        );
        assert_eq!(ability.spec.targets.len(), 1);
        assert_eq!(
            ability.spec.targets[0].predicate,
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
        );
        let program = &ability.program;
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::PreventChosenSourceDamageToTarget,
                continuation_slot: Some(0),
                ..
            }
        )));
    }
}
