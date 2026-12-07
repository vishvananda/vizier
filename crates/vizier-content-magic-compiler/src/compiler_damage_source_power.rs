use vizier_rules::{CaptureKind, CaptureSpec, Operation, Program, ProposalKind, ValueType};

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    let [target_spec] = spec.targets.as_slice() else {
        return None;
    };
    if target_spec.minimum != 1 || target_spec.maximum != 1 || !target_spec.distinct {
        return None;
    }
    if !matches!(
        spec.effects.as_slice(),
        [crate::EffectSpec::Primitive(
            crate::EffectPrimitive::DealDamage {
                kind: (),
                amount: crate::NumberExpr::Variable(crate::NumberVariable::Star),
                recipient: crate::EffectRecipient::Target,
            }
        )]
    ) {
        return None;
    }

    let mut program = crate::compiler_numeric::object_value_change(
        crate::EffectRecipient::Target,
        crate::ObjectNumericValue::Power,
        ProposalKind::Damage,
        1,
    )?;
    program.captures.push(CaptureSpec {
        tag: 0,
        kind: CaptureKind::SourceAtCreation,
        value_type: ValueType::Object,
    });
    program.operations.insert(
        0,
        Operation::Capture {
            capture_tag: 0,
            value: program.parameters[0],
        },
    );
    Some(program)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::lower;
    use vizier_rules::{Operation, ProposalKind, QueryKind, Register, ValueType};

    pub(crate) fn lowers_damage_equal_to_the_activating_creatures_power() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "{T}: This creature deals damage equal to its power to any target.",
            "Creature",
        );
        let program = crate::compiler::lower_one_effect_spec(&card.abilities[0].spec)
            .expect("source power damage compiler dispatch");
        let source = program.parameters[0];
        let target = program.parameters[1];
        let power = Register::new(2, ValueType::Int);
        assert_eq!(program.captures[0].tag, 0);
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Query {
                out,
                kind: QueryKind::ObjectPower,
                inputs,
            } if *out == power && inputs == &[source]
        )));
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs,
            } if inputs == &[target, Register::new(6, ValueType::Int)]
        )));
        assert_attached_damage_round_trips();
    }

    fn assert_attached_damage_round_trips() {
        let rules = crate::default_ruleset().expect("rules");
        for (oracle, rendered) in [
            (
                "Enchant creature\nEnchanted creature has \"{T}: This creature deals damage equal to its power to any target.\"",
                "Enchant creature\nEnchanted creature has \"{T}: This creature deals damage equal to its power to any target.\"",
            ),
            (
                "Enchant creature you control\n{R}: Enchanted creature deals 1 damage to target creature with flying.",
                "Enchant creature you control\n{R}: Enchanted creature deals 1 damage to target creature with flying.",
            ),
            (
                "Enchant creature\nEnchanted creature has \"{T}: This creature deals 1 damage to target creature.\"\nAs long as enchanted creature is a Wizard, it has \"{T}: This creature deals 2 damage to target creature.\"",
                "Enchant creature\nEnchanted creature has \"{T}: This creature deals 1 damage to target creature.\"\nAs long as enchanted creature is a Wizard, it has \"{T}: This creature deals 2 damage to target creature.\"",
            ),
            (
                "Enchant creature\nEnchanted creature has haste and \"{T}: This creature deals 1 damage to any target.\"",
                "Enchant creature\nEnchanted creature has haste and \"{T}: This creature deals 1 damage to any target.\"",
            ),
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000901",
                "name": "Generic Attached Damage Aura", "layout": "normal",
                "type_line": "Enchantment — Aura", "oracle_text": oracle,
                "mana_cost": "{R}", "keywords": ["Enchant"],
            })
            .to_string();
            let card = crate::compile_oracle_fixture(&source, &rules).expect("compile Aura");
            let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("evidence");
            let bytes =
                crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
            let loaded = crate::load_cardpack(&bytes).expect("decode");
            assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), bytes);
            let report =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{oracle}: {:?}", report.errors);
            assert_eq!(
                report.plain_text(&loaded.catalog).expect("rules text"),
                rendered
            );
        }
    }

    pub(crate) fn rejects_non_power_damage_and_variable_target_counts() {
        let fixed = crate::compiler_activated_tests::compile_activation_fixture(
            "{T}: This creature deals 2 damage to any target.",
            "Creature",
        );
        assert!(lower(&fixed.abilities[0].spec).is_none());

        let mut card = crate::compiler_activated_tests::compile_activation_fixture(
            "{T}: This creature deals damage equal to its power to any target.",
            "Creature",
        );
        let spec = &mut card.abilities[0].spec;
        spec.targets[0].maximum = 2;
        assert!(lower(spec).is_none());
    }
}
