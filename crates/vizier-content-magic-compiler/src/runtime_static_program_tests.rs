use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, CaptureKind, CaptureSpec, ContributionKind, IR_VERSION, Operation,
    Program, ProgramKind, Register, ValueType,
};

use super::*;

#[test]
fn decodes_only_the_canonical_static_program_shape() {
    let power = Register::new(0, ValueType::Int);
    let toughness = Register::new(1, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstInt {
                out: power,
                value: 1,
            },
            Operation::ConstInt {
                out: toughness,
                value: 2,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ModifyPowerToughness,
                inputs: vec![power, toughness],
            },
            Operation::Return,
        ],
    };
    assert_eq!(
        decode_static_operation(&program),
        Ok(StaticOperation::ModifyPowerToughness {
            power: 1,
            toughness: 2,
            keyword: None,
        })
    );

    let mut compound = program.clone();
    compound.operations.pop();
    let keyword = Register::new(2, ValueType::Int);
    compound.operations.extend([
        Operation::ConstInt {
            out: keyword,
            value: GrantedKeyword::Islandwalk.runtime_tag(),
        },
        Operation::EmitContribution {
            kind: ContributionKind::GrantKeyword,
            inputs: vec![keyword],
        },
        Operation::Return,
    ]);
    assert_eq!(
        decode_static_operation(&compound),
        Ok(StaticOperation::ModifyPowerToughness {
            power: 1,
            toughness: 2,
            keyword: Some(GrantedKeyword::Islandwalk),
        })
    );

    let mut invalid = program;
    invalid.kind = ProgramKind::Resolution;
    assert_eq!(decode_static_operation(&invalid), Err(StaticProgramError));

    let ordinal = Register::new(0, ValueType::Int);
    let targeted = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        }],
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstInt {
                out: ordinal,
                value: 7,
            },
            Operation::ConstBool {
                out: Register::new(1, ValueType::Bool),
                value: false,
            },
            Operation::EmitContribution {
                kind: ContributionKind::GrantAbility,
                inputs: vec![ordinal, Register::new(1, ValueType::Bool)],
            },
            Operation::Return,
        ],
    };
    let targeted_operation = decode_static_operation(&targeted).expect("targeted grant ability");
    assert_eq!(
        targeted_operation,
        StaticOperation::GrantAbility {
            independent: false,
            ordinal: 7,
            only_if_no_rampage: false
        }
    );
    assert_eq!(
        targeted_operation.characteristic_target_capture_for_program(&targeted),
        Ok(Some(0))
    );

    assert_ice_capability_cards_compile_and_render();
}

fn assert_ice_capability_cards_compile_and_render() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let cards = [
        r#"{"oracle_id":"d2853bad-a751-45ee-8269-24b0cdbc5c6b","name":"Forbidden Lore","layout":"normal","mana_cost":"{2}{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nEnchanted land has \"{T}: Target creature gets +2/+1 until end of turn.\"","keywords":["Enchant"]}"#,
        r#"{"oracle_id":"8ea941aa-ee0c-4830-912a-0c672546aa0c","name":"Soul Kiss","layout":"normal","mana_cost":"{2}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\n{B}, Pay 1 life: Enchanted creature gets +2/+2 until end of turn. Activate no more than three times each turn.","keywords":["Enchant"]}"#,
        r#"{"oracle_id":"909201e5-5599-442a-9e4f-ff61f187e957","name":"Walking Wall","layout":"normal","mana_cost":"{4}","type_line":"Artifact Creature — Wall","oracle_text":"Defender\n{3}: This creature gets +3/-1 until end of turn and can attack this turn as though it didn't have defender. Activate only once each turn.","power":"0","toughness":"6","keywords":["Defender"]}"#,
        r#"{"oracle_id":"7c59ad65-ad1f-4dc4-bcf2-ea6b2b48fad8","name":"Infinite Hourglass","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"At the beginning of your upkeep, put a time counter on this artifact.\nAll creatures get +1/+0 for each time counter on this artifact.\n{3}: Remove a time counter from this artifact. Any player may activate this ability but only during any upkeep step."}"#,
    ];
    let compiled = cards
        .iter()
        .map(|card| crate::compile_oracle_fixture(card, &ruleset).expect("ICE card"))
        .collect::<Vec<_>>();

    assert!(compiled.iter().all(|card| {
        matches!(
            card.coverage.status,
            crate::CoverageStatus::Parsed | crate::CoverageStatus::Native
        )
    }));
    let soul = compiled[1]
        .abilities
        .iter()
        .find(|ability| ability.mechanic_id == "continuous.pump_until_end_of_turn")
        .expect("Soul Kiss pump ability");
    assert_eq!(
        soul.spec.additional_costs,
        vec![crate::AdditionalCostSpec::PayLife(
            crate::NumberExpr::Constant(1)
        )]
    );
    assert_eq!(
        soul.spec
            .activation
            .as_ref()
            .expect("Soul Kiss activation")
            .tracking,
        crate::ActivationTracking::AtMostEachTurn(3)
    );

    let wall = compiled[2]
        .abilities
        .iter()
        .find(|ability| {
            ability.mechanic_id == "continuous.pump_and_ignore_defender_until_end_of_turn"
        })
        .expect("Walking Wall activation");
    assert_eq!(
        wall.spec
            .activation
            .as_ref()
            .expect("Wall activation")
            .tracking,
        crate::ActivationTracking::OnceEachTurn
    );
    assert!(matches!(
        wall.spec.effects.as_slice(),
        [
            crate::EffectSpec::Pump {
                power: crate::NumberExpr::Constant(3),
                toughness: crate::NumberExpr::Constant(-1),
                recipient: crate::EffectRecipient::Source,
            },
            crate::EffectSpec::CanAttackAsThoughNoDefenderUntilEndOfTurn { selector: None },
        ]
    ));
    assert!(
        compiled[3]
            .abilities
            .iter()
            .any(|ability| ability.mechanic_id == "continuous.source_counter_power_toughness")
    );
    let hourglass_ability = compiled[3]
        .abilities
        .iter()
        .find(|ability| {
            ability.spec.activation.as_ref().is_some_and(|activation| {
                activation.authority == crate::ActivationAuthority::AnyPlayer
            })
        })
        .expect("Infinite Hourglass activation");
    let hourglass_activation = hourglass_ability
        .spec
        .activation
        .as_ref()
        .expect("Infinite Hourglass activation cost");
    assert_eq!(hourglass_activation.source_counter_cost, None);
    assert_eq!(
        hourglass_activation.timing,
        crate::ActivationTiming::during_step(crate::TriggerStep::Upkeep, false)
    );
    assert_eq!(
        hourglass_activation.authority,
        crate::ActivationAuthority::AnyPlayer
    );
    assert!(matches!(
        hourglass_ability.spec.effects.as_slice(),
        [crate::EffectSpec::ChangeSourceCounters {
            counter: crate::CounterKind::Time,
            amount: crate::ResolutionNumberExpression::Constant(-1),
            maximum: None,
        }]
    ));
    let source = cards.join("\n");
    let evidence = crate::draft_evidence(&compiled).expect("ICE evidence");
    let bytes = crate::OracleGrammarCompiler::shared()
        .expect("pinned grammar")
        .compile_cardpack_artifact(&source, &evidence)
        .expect("ICE artifact");
    let pack = crate::load_cardpack(&bytes).expect("loaded ICE artifact");
    assert_eq!(
        crate::encode_cardpack(&pack).expect("re-encoded ICE artifact"),
        bytes
    );
    crate::catalog_ability_shapes(&pack.catalog).expect("ICE ability shapes");
    let renderer = vizier_content_magic::RulesTextRenderer::new(
        &pack.catalog,
        vizier_content_magic::ReminderPolicy::None,
    );
    for source in cards {
        let source = serde_json::from_str::<crate::CardSource>(source).expect("ICE source");
        let card = pack
            .catalog
            .id_for_oracle(&source.oracle_id)
            .expect("ICE catalog card");
        let report = renderer.render_card(card);
        assert!(report.is_complete(), "{:?}", report.errors);
        let expected = source.oracle_text.expect("ICE Oracle text");
        assert_eq!(
            report.plain_text(&pack.catalog).expect("typed rules text"),
            expected
        );
    }

    assert_zero_activation_limit_is_rejected(&pack);
}

/// A per-turn activation limit permits at least one activation, so a zero
/// count is not a catalog that owned-graph admission may encode.
fn assert_zero_activation_limit_is_rejected(pack: &crate::LoadedCardPack) {
    let mut malformed = pack.clone();
    let ability = malformed
        .catalog
        .abilities
        .iter_mut()
        .find(|ability| {
            ability.activation.as_ref().is_some_and(|activation| {
                matches!(
                    activation.tracking,
                    vizier_content_magic::ActivationTracking::AtMostEachTurn(_)
                )
            })
        })
        .expect("Soul Kiss activation limit");
    ability.activation.as_mut().expect("activation").tracking =
        vizier_content_magic::ActivationTracking::AtMostEachTurn(0);
    malformed.manifest.catalog_hash = malformed.catalog.canonical_hash();
    assert_eq!(
        crate::encode_cardpack(&malformed),
        Err(crate::ArtifactError::InvalidReference)
    );
}

#[test]
fn controller_contribution_requires_canonical_typed_operation() {
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::EmitContribution {
                kind: ContributionKind::SetController,
                inputs: Vec::new(),
            },
            Operation::Return,
        ],
    };
    assert_eq!(
        decode_static_operation(&program),
        Ok(StaticOperation::SetControllerToSourceController)
    );

    program.kind = ProgramKind::Resolution;
    assert_eq!(decode_static_operation(&program), Err(StaticProgramError));
    program.kind = ProgramKind::ContinuousContribution;
    let Operation::EmitContribution { inputs, .. } = &mut program.operations[0] else {
        unreachable!()
    };
    inputs.push(Register::new(0, ValueType::Player));
    assert_eq!(decode_static_operation(&program), Err(StaticProgramError));

    let mut entry = crate::compiler_entry::enters_tapped_program();
    assert_eq!(
        decode_static_operation(&entry),
        Ok(StaticOperation::EntersTapped)
    );
    entry.kind = ProgramKind::ContinuousContribution;
    assert_eq!(decode_static_operation(&entry), Err(StaticProgramError));
}

#[test]
fn captured_controller_contribution_names_both_typed_captures() {
    let controller = Register::new(0, ValueType::Target);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: vec![
            CaptureSpec {
                tag: 0,
                kind: CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            },
            CaptureSpec {
                tag: 1,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Target,
            },
        ],
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::LoadCapture {
                out: controller,
                capture_tag: 1,
            },
            Operation::EmitContribution {
                kind: ContributionKind::SetControllerToCapturedPlayer,
                inputs: vec![controller],
            },
            Operation::Return,
        ],
    };

    assert_eq!(
        decode_static_operation(&program),
        Ok(StaticOperation::SetCapturedController {
            target_capture: 0,
            controller_capture: 1,
        })
    );
}

#[test]
fn unique_life_leader_controller_program_composes_existing_effect_creation() {
    let effect = EffectSpec::SetControllerToUniqueGreatestLifePlayer {
        recipient: EffectRecipient::Source,
    };
    let resolution =
        crate::compiler_effects::lower_direct_effect(&effect, AbilityKind::Triggered, false)
            .expect("controller resolution");
    vizier_rules::verify(&resolution, &vizier_rules::NativeRegistry::default())
        .expect("verified controller resolution");
    assert!(resolution.operations.iter().any(|operation| matches!(
        operation,
        Operation::Select {
            selector: vizier_rules::SelectorKind::PlayersInSetWithUniqueGreatestLifeTotal,
            maximum: 1,
            ..
        }
    )));
    assert!(resolution.operations.iter().any(|operation| matches!(
        operation,
        Operation::ForEach { operations, .. }
            if operations.iter().any(|nested| matches!(
                nested,
                Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::CreateContinuousEffect,
                    ..
                }
            ))
    )));

    let spec = AbilitySpec {
        kind: AbilityKind::Triggered,
        active_zones: vec![AbilityZone::Battlefield],
        activation: None,
        additional_costs: Vec::new(),
        target_count_cost_increase: None,
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
        targets: Vec::new(),
        mode_choice: None,
        trigger: None,
        resolution_payment: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
        resolution_objects: Vec::new(),
        resolution_mana_spend_restrictions: Vec::new(),
        effects: vec![effect],
        duration: None,
    };
    let contributions = crate::compiler_continuous_effect::contributions(&spec);
    let [contribution] = contributions.as_slice() else {
        panic!("one controller contribution")
    };
    vizier_rules::verify(contribution, &vizier_rules::NativeRegistry::default())
        .expect("verified controller contribution");
    assert_eq!(
        decode_static_operation(contribution),
        Ok(StaticOperation::SetCapturedController {
            target_capture: 0,
            controller_capture: 1,
        })
    );
}
