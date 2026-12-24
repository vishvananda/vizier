use vizier_rules::Program;

pub(super) fn lower_spec(spec: &crate::AbilitySpec) -> Option<Program> {
    crate::compiler_continuous_effect::characteristic_resolution(spec)
}

#[cfg(test)]
mod tests {
    use vizier_rules::ObjectPredicate;

    use crate::{ActivationTiming, AdditionalCostSpec, CardTypeChangeMode, PermanentType};

    fn assert_type_change(ability: &crate::CompiledAbility, name: &str, mode: CardTypeChangeMode) {
        use vizier_rules::{ContributionKind, Operation};
        let mask = PermanentType::Artifact.runtime_bit() | PermanentType::Creature.runtime_bit();
        let tag = vizier_content_magic::characteristic_subtype_tag(name).unwrap();
        assert!(ability.continuous_programs.iter().any(|program| matches!(
            program.operations.as_slice(), [
                Operation::ConstInt { out: a, value: types },
                Operation::ConstInt { out: b, value: change },
                Operation::ConstInt { out: c, value: subtype },
                Operation::EmitContribution { kind: ContributionKind::ChangeCardTypes, inputs },
                Operation::Return,
            ] if *types == i64::from(mask) && *change == mode.runtime_tag()
                && *subtype == tag && inputs.as_slice() == [*a,*b,*c]
        )));
    }

    fn assert_duration(ability: &crate::CompiledAbility, duration: &vizier_rules::DurationKind) {
        assert!(ability.program.operations.iter().any(|op| matches!(op,
            vizier_rules::Operation::ConstDuration { value, .. } if value == duration
        )));
    }

    fn assert_fixed_base(ability: &crate::CompiledAbility, power: i64, toughness: i64) {
        use vizier_rules::{ContributionKind, Operation};
        let captures = ability
            .continuous_programs
            .iter()
            .find_map(|program| match program.operations.as_slice() {
                [
                    Operation::LoadCapture {
                        out: p,
                        capture_tag: pt,
                    },
                    Operation::LoadCapture {
                        out: t,
                        capture_tag: tt,
                    },
                    Operation::EmitContribution {
                        kind: ContributionKind::SetBasePowerToughness,
                        inputs,
                    },
                    Operation::Return,
                ] if inputs.as_slice() == [*p, *t] => Some((*pt, *tt)),
                _ => None,
            })
            .expect("base power and toughness contribution");
        for (tag, expected) in [(captures.0, power), (captures.1, toughness)] {
            assert!(ability.program.operations.iter().any(|op| matches!(op,
                Operation::ConstInt { out, value } if *value == expected
                    && ability.program.operations.iter().any(|capture| matches!(capture,
                        Operation::Capture { capture_tag, value } if *capture_tag == tag && value == out
                    ))
            )));
        }
    }

    fn assert_mana_value_base(ability: &crate::CompiledAbility) {
        use vizier_rules::{ContributionKind, Operation, QueryKind};
        let selector = ability.program.parameters[0];
        assert!(ability.continuous_programs.iter().any(|program| {
            match program.operations.as_slice() {
                [
                    Operation::Query {
                        out,
                        kind: QueryKind::ObjectManaValue,
                        inputs: objects,
                    },
                    Operation::EmitContribution {
                        kind: ContributionKind::SetBasePowerToughness,
                        inputs,
                    },
                    Operation::Return,
                ] => {
                    objects.as_slice() == program.parameters.as_slice()
                        && objects.len() == 1
                        && inputs.as_slice() == [*out, *out]
                }
                [
                    Operation::LoadCapture {
                        out: power,
                        capture_tag: p,
                    },
                    Operation::LoadCapture {
                        out: toughness,
                        capture_tag: t,
                    },
                    Operation::EmitContribution {
                        kind: ContributionKind::SetBasePowerToughness,
                        inputs,
                    },
                    Operation::Return,
                ] => {
                    inputs.as_slice() == [*power, *toughness]
                        && [p, t].iter().all(|tag| {
                            ability.program.operations.iter().any(|op| {
                                matches!(op,
                        Operation::Capture { capture_tag, value } if capture_tag == *tag
                            && ability.program.operations.iter().any(|op| matches!(op,
                                Operation::Query { out, kind: QueryKind::TargetManaValue, inputs }
                                    if out == value && inputs.as_slice() == [selector])))
                            })
                        })
                }
                _ => false,
            }
        }));
    }

    fn assert_type_change_without_subtype(ability: &crate::CompiledAbility, mask: u8) {
        use vizier_rules::{ContributionKind, Operation};
        assert!(ability.continuous_programs.iter().any(|program| matches!(
            program.operations.as_slice(),
            [Operation::ConstInt { out: a, value: types },
             Operation::ConstInt { out: b, value: mode },
             Operation::ConstInt { out: c, value: subtype },
             Operation::EmitContribution { kind: ContributionKind::ChangeCardTypes, inputs },
             Operation::Return]
                if *types == i64::from(mask) && *mode == CardTypeChangeMode::RetainExisting.runtime_tag()
                    && *subtype == -1 && inputs.as_slice() == [*a, *b, *c]
        )));
    }

    #[test]
    fn kindred_artifact_animation_retains_types_and_renders() {
        let rules = crate::default_ruleset().unwrap();
        for (oracle, subtype, mana_value) in [
            (
                "{4}: This artifact becomes a 4/4 artifact creature until end of turn.",
                None,
                false,
            ),
            (
                "{4}: This artifact becomes a 4/4 Golem artifact creature until end of turn.",
                Some("Golem"),
                false,
            ),
            (
                "{4}: Target noncreature artifact becomes an artifact creature with power and toughness each equal to its mana value until end of turn.",
                None,
                true,
            ),
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000681",
                "name": "Generic Kindred Animator", "layout": "normal", "mana_cost": "{3}",
                "type_line": "Kindred Artifact — Eldrazi", "oracle_text": oracle,
            });
            let compiled = crate::compile_json_line(&source.to_string(), &rules).unwrap();
            let ability = &compiled.abilities[0];
            if let Some(subtype) = subtype {
                assert_type_change(
                    ability,
                    subtype,
                    CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
                );
            } else {
                assert_type_change_without_subtype(
                    ability,
                    PermanentType::Artifact.runtime_bit() | PermanentType::Creature.runtime_bit(),
                );
            }
            assert_duration(ability, &vizier_rules::DurationKind::UntilEndOfTurn);
            if mana_value {
                assert_mana_value_base(ability);
            } else {
                assert_fixed_base(ability, 4, 4);
            }
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
            linked.verify(&ability.program).unwrap();
            for program in &ability.continuous_programs {
                linked.verify(program).unwrap();
            }
            let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), oracle);
        }
    }

    #[test]
    fn fixed_and_mana_value_animation_clauses_compose_without_card_identity() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let jade = r#"{"oracle_id":"00000000-0000-4000-8000-000000000170","name":"Any Statue","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{2}: This artifact becomes a 3/6 Golem artifact creature until end of combat. Activate only during combat."}"#;
        let node = crate::compile_json_line(jade, &ruleset).unwrap();
        assert_type_change(
            &node.abilities[0],
            "Golem",
            CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
        );
        let ability = &node.abilities[0];
        assert_eq!(
            ability.spec.activation.as_ref().unwrap().timing,
            ActivationTiming::Combat
        );
        assert_duration(ability, &vizier_rules::DurationKind::UntilEndOfCombat);
        assert_fixed_base(ability, 3, 6);

        let factory = r#"{"oracle_id":"00000000-0000-4000-8000-000000000171","name":"Any Factory","layout":"normal","type_line":"Land","oracle_text":"{1}: This land becomes a 2/2 Assembly-Worker artifact creature until end of turn. It's still a land."}"#;
        let node = crate::compile_json_line(factory, &ruleset).unwrap();
        assert_type_change(
            &node.abilities[0],
            "Assembly-Worker",
            CardTypeChangeMode::RetainExisting,
        );
        let ability = &node.abilities[0];
        assert_duration(ability, &vizier_rules::DurationKind::UntilEndOfTurn);
        assert_fixed_base(ability, 2, 2);

        let poltergeist = r#"{"oracle_id":"00000000-0000-4000-8000-000000000172","name":"Any Poltergeist","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Creature — Spirit","oracle_text":"{T}: Until your next upkeep, target noncreature artifact becomes an artifact creature with power and toughness each equal to its mana value.","power":"1","toughness":"1"}"#;
        let node = crate::compile_json_line(poltergeist, &ruleset).expect("mana-value animation");
        let actual = &node.abilities[0];
        assert!(actual.spec.activation.as_ref().unwrap().taps_source);
        let artifact = ObjectPredicate::CardTypes(PermanentType::Artifact.runtime_bit());
        let creature = ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit());
        assert_eq!(
            actual.spec.targets,
            [crate::ability_spec::one(
                crate::TargetSpecPredicate::ObjectMatching {
                    domain: vizier_content_magic::TargetObjectDomain::Permanent,
                    predicate: ObjectPredicate::All(vec![
                        artifact,
                        ObjectPredicate::Not(Box::new(creature))
                    ]),
                    inputs: vec![],
                }
            )]
        );
        assert_duration(
            actual,
            &vizier_rules::DurationKind::UntilNextStep {
                player: vizier_rules::DurationPlayer::EffectController,
                step: vizier_rules::DurationStep::Upkeep,
            },
        );
        assert_mana_value_base(actual);
        assert_type_change_without_subtype(
            actual,
            PermanentType::Artifact.runtime_bit() | PermanentType::Creature.runtime_bit(),
        );

        let spellshaper = r#"{"oracle_id":"00000000-0000-4000-8000-000000000249","name":"Generic Artifact Animator","layout":"normal","mana_cost":"{2}","type_line":"Artifact Creature — Spellshaper","oracle_text":"{1}, {T}, Discard a card: Target noncreature artifact becomes an artifact creature with power and toughness each equal to its mana value until end of turn. (It retains its abilities.)"}"#;
        let spellshaper = crate::compile_oracle_fixture(spellshaper, &ruleset)
            .expect("additional-cost animation");
        let ability = &spellshaper.abilities[0];
        assert!(ability.spec.activation.as_ref().unwrap().taps_source);
        assert_eq!(
            ability.spec.additional_costs,
            [AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::DiscardChosenCard
            )]
        );
        assert_eq!(
            ability.spec.targets,
            [crate::ability_spec::one(
                crate::TargetSpecPredicate::ObjectMatching {
                    domain: vizier_content_magic::TargetObjectDomain::Permanent,
                    predicate: ObjectPredicate::All(vec![
                        ObjectPredicate::CardTypes(PermanentType::Artifact.runtime_bit()),
                        ObjectPredicate::Not(Box::new(ObjectPredicate::CardTypes(
                            PermanentType::Creature.runtime_bit()
                        ))),
                    ]),
                    inputs: vec![],
                }
            )]
        );
        assert_duration(ability, &vizier_rules::DurationKind::UntilEndOfTurn);
        assert_mana_value_base(ability);
        assert_type_change_without_subtype(
            ability,
            PermanentType::Artifact.runtime_bit() | PermanentType::Creature.runtime_bit(),
        );

        let transmogrant = r#"{"oracle_id":"00000000-0000-4000-8000-000000000176","name":"Any Transmogrant","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{T}, Sacrifice this artifact: Put a +1/+1 counter on target nonartifact creature. That creature becomes an artifact in addition to its other types."}"#;
        let node = crate::compile_json_line(transmogrant, &ruleset)
            .expect("type-only characteristic change");
        let ability = &node.abilities[0];
        let activation = ability.spec.activation.as_ref().unwrap();
        assert!(activation.taps_source && activation.source_disposition.is_sacrifice());
        assert_eq!(
            ability.spec.targets,
            [crate::ability_spec::one(
                crate::TargetSpecPredicate::ObjectMatching {
                    domain: vizier_content_magic::TargetObjectDomain::Permanent,
                    predicate: ObjectPredicate::All(vec![
                        ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
                        ObjectPredicate::Not(Box::new(ObjectPredicate::CardTypes(
                            PermanentType::Artifact.runtime_bit()
                        ))),
                    ]),
                    inputs: vec![],
                }
            )]
        );
        assert_duration(ability, &vizier_rules::DurationKind::Permanent);
        assert_type_change_without_subtype(ability, PermanentType::Artifact.runtime_bit());
        assert!(ability.program.operations.iter().any(|op| matches!(op,
            vizier_rules::Operation::ProposeEvent { kind: vizier_rules::ProposalKind::CounterChange, inputs }
                if inputs.len() == 3
                    && ability.program.operations.iter().any(|constant| matches!(constant,
                        vizier_rules::Operation::ConstInt { out, value } if *out == inputs[1] && *value == crate::CounterKind::PlusOnePlusOne.runtime_tag()
                    ))
                    && ability.program.operations.iter().any(|constant| matches!(constant,
                        vizier_rules::Operation::ConstInt { out, value: 1 } if *out == inputs[2]
                    ))
        )));
    }

    #[test]
    fn printed_liquimetal_coating_retains_types_and_renders() {
        let source = r#"{"oracle_id":"f4bdc551-c2eb-4a34-a3e3-b4a017c925af","name":"Liquimetal Coating","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{T}: Target permanent becomes an artifact in addition to its other types until end of turn."}"#;
        let base = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(source, &base).expect("printed card");
        let ability = &compiled.abilities[0];
        assert!(ability.spec.activation.as_ref().unwrap().taps_source);
        assert_eq!(
            ability.spec.targets,
            [crate::ability_spec::one(
                crate::TargetSpecPredicate::Permanent
            )]
        );
        assert_duration(ability, &vizier_rules::DurationKind::UntilEndOfTurn);
        assert_type_change_without_subtype(ability, PermanentType::Artifact.runtime_bit());
        let ruleset = crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &ruleset).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).unwrap(),
            "{T}: Target permanent becomes an artifact in addition to its other types until end of turn."
        );
    }

    #[test]
    fn animation_axes_render_back_to_canonical_rules_text() {
        let base_ruleset = crate::default_ruleset().expect("ruleset");
        for (source, expected) in [
            (
                r#"{"oracle_id":"00000000-0000-4000-8000-000000000173","name":"Any Statue","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{2}: This artifact becomes a 3/6 Golem artifact creature until end of combat. Activate only during combat."}"#,
                "{2}: This artifact becomes a 3/6 Golem artifact creature until end of combat. Activate only during combat.",
            ),
            (
                r#"{"oracle_id":"00000000-0000-4000-8000-000000000174","name":"Any Factory","layout":"normal","type_line":"Land","oracle_text":"{T}: Add {C}.\n{1}: This land becomes a 2/2 Assembly-Worker artifact creature until end of turn. It's still a land.\n{T}: Target Assembly-Worker creature gets +1/+1 until end of turn."}"#,
                "{T}: Add {C}.\n{1}: This land becomes a 2/2 Assembly-Worker artifact creature until end of turn. It's still a land.\n{T}: Target Assembly-Worker creature gets +1/+1 until end of turn.",
            ),
            (
                r#"{"oracle_id":"00000000-0000-4000-8000-000000000175","name":"Any Poltergeist","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Creature — Spirit","oracle_text":"{T}: Until your next upkeep, target noncreature artifact becomes an artifact creature with power and toughness each equal to its mana value.","power":"1","toughness":"1"}"#,
                "{T}: Until your next upkeep, target noncreature artifact becomes an artifact creature with power and toughness each equal to its mana value.",
            ),
            (
                r#"{"oracle_id":"00000000-0000-4000-8000-000000000249","name":"Generic Artifact Animator","layout":"normal","mana_cost":"{2}","type_line":"Artifact Creature — Spellshaper","oracle_text":"{1}, {T}, Discard a card: Target noncreature artifact becomes an artifact creature with power and toughness each equal to its mana value until end of turn. (It retains its abilities.)"}"#,
                "{1}, {T}, Discard a card: Target noncreature artifact becomes an artifact creature with power and toughness each equal to its mana value until end of turn.",
            ),
            (
                r#"{"oracle_id":"00000000-0000-4000-8000-000000000177","name":"Any Transmogrant","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{T}, Sacrifice this artifact: Put a +1/+1 counter on target nonartifact creature. That creature becomes an artifact in addition to its other types."}"#,
                "{T}, Sacrifice this artifact: Put a +1/+1 counter on target nonartifact creature. That creature becomes an artifact in addition to its other types.",
            ),
        ] {
            let compiled =
                crate::compile_oracle_fixture(source, &base_ruleset).expect("animation card");
            let ruleset = crate::ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            for ability in &compiled.abilities {
                ruleset.verify(&ability.program).expect("verified ability");
                for program in &ability.continuous_programs {
                    ruleset.verify(program).expect("verified contribution");
                }
            }
            let catalog = crate::build_catalog(vec![compiled], &ruleset).expect("catalog");
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).expect("plain text"), expected);
        }
    }
}
