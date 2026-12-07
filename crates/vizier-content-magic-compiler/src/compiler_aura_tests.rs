use super::{compile_json_line, default_ruleset};
use crate::{AbilityAst, BasicLandType, EffectSpec, StaticOperation, TargetSpecPredicate};
use vizier_rules::{ActionKind, ContributionKind, Operation, QueryKind};

#[test]
fn chosen_basic_land_type_aura_compiles_without_card_identity() {
    crate::compiler_aura_characteristics::named_activated::tests::honest_work_oracle_compiles_as_typed_aura_support();
    crate::compiler_aura::characteristics::qualified_tests::qualified_aura_targets_compile_render_and_preserve_each_filter();
    crate::compiler_licid_tests::every_mana_kind_compiles_and_round_trips_typed_program_and_text();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000050a","name":"Any Chosen Terrain","layout":"normal","mana_cost":"{U}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nAs this Aura enters, choose a basic land type.\nEnchanted land is the chosen type.","colors":["U"],"keywords":["Enchant"]}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("chosen-type Aura");

    assert_eq!(compiled.abilities.len(), 3);
    assert!(matches!(
        compiled.abilities[1].ast,
        AbilityAst::StaticEffects { ref effects, .. }
            if effects == &[crate::EffectSpec::EntersChooseValues {
                choices: vec![crate::EntryValueKind::BasicLandType].into(),
            }]
    ));
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[1].program),
        Ok(StaticOperation::EntersChooseValues {
            choices: vec![crate::EntryValueKind::BasicLandType],
        })
    );
    assert!(
        compiled.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ChooseEntryValue,
                    ..
                }
            ))
    );
    assert!(
        compiled.abilities[1]
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
    );
    assert!(matches!(
        &compiled.abilities[2].ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::StaticAttachedChosenBasicLandType {
                selector,
            }] if selector.attached_to_source())
    ));
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[2].program),
        Ok(StaticOperation::SetAttachedChosenBasicLandType)
    );
    assert!(
        compiled.abilities[2]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        kind: QueryKind::ObjectChosenBasicLandType,
                        ..
                    }
                )
            })
    );
    assert!(
        compiled.abilities[2]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::EmitContribution {
                        kind: ContributionKind::SetBasicLandType,
                        ..
                    }
                )
            })
    );
    assert!(
        compiled.abilities[2]
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
    );
    assert!(matches!(
        compiled.abilities[2].spec.effects.as_slice(),
        [EffectSpec::StaticAttachedChosenBasicLandType { selector }]
            if selector.attached_to_source()
                && selector.permanent_types == [crate::PermanentType::Land]
    ));

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000402","name":"Any Two-Type Terrain","layout":"normal","mana_cost":"{U}{U}","type_line":"Enchantment","oracle_text":"Cumulative upkeep {2} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nAs this enchantment enters, choose two basic land types.\nBasic lands of the first chosen type are the second chosen type.","keywords":["Cumulative upkeep"]}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("two chosen land types");
    assert_eq!(compiled.abilities.len(), 3);
    assert!(matches!(
        compiled.abilities[1].spec.effects.as_slice(),
        [EffectSpec::EntersChooseValues { choices: crate::ability_spec::EntryChoiceSpec::Values(choices) }]
            if choices == &[crate::EntryValueKind::BasicLandType,
                crate::EntryValueKind::BasicLandType]
    ));
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[2].program),
        Ok(StaticOperation::SetAttachedChosenBasicLandType)
    );
    assert!(matches!(
        compiled.abilities[2].spec.effects.as_slice(),
        [EffectSpec::StaticAttachedChosenBasicLandType { selector }]
            if selector.object_relation == crate::StaticObjectRelation::Any
                && selector.permanent_types == [crate::PermanentType::Land]
    ));
    assert!(
        compiled.abilities[0]
            .spec
            .trigger
            .as_ref()
            .and_then(|trigger| trigger.resolution_payment.as_ref())
            .is_some_and(|payment| {
                matches!(
                    payment.cost,
                    crate::ResolutionPaymentCostSpec::PerSourceCounter {
                        counter: crate::CounterKind::Age,
                        ..
                    }
                )
            })
    );
}

#[test]
fn global_basic_land_type_compiles_without_card_identity() {
    crate::compiler_licid_tests::near_misses_are_refused_without_erasing_a_clause();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000509","name":"Any Global Conversion","layout":"normal","mana_cost":"{2}{W}{W}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, sacrifice this enchantment unless you pay {W}{W}.\nAll Mountains are Plains.","colors":["W"]}"#;
    let compiled = compile_json_line(source, &ruleset).expect("global land-type effect");

    assert_eq!(compiled.abilities.len(), 2);
    assert!(matches!(
        &compiled.abilities[1].ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::StaticBasicLandType {
                land_type: BasicLandType::Plains,
                selector,
                nonbasic_only: false,
            }] if selector.permanent_types == [crate::PermanentType::Land]
                && selector.subtypes == ["Mountain"]
                && !selector.attached_to_source())
    ));
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[1].program),
        Ok(StaticOperation::SetBasicLandType(BasicLandType::Plains))
    );
}

#[test]
fn attached_basic_land_type_compiles_without_card_identity() {
    crate::compiler_licid_tests::attached_abilities_compile_with_the_same_transformation();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000508","name":"Any Bog Aura","layout":"normal","mana_cost":"{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nEnchanted land is a Swamp.","colors":["B"],"keywords":["Enchant"]}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("land-type Aura");

    assert_eq!(compiled.abilities.len(), 2);
    assert!(matches!(
        &compiled.abilities[1].ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::StaticBasicLandType {
                land_type: BasicLandType::Swamp,
                ..
            }])
    ));
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[1].program),
        Ok(StaticOperation::SetBasicLandType(BasicLandType::Swamp))
    );
    assert!(matches!(
        compiled.abilities[1].spec.effects.as_slice(),
        [EffectSpec::StaticBasicLandType {
            land_type: BasicLandType::Swamp,
            selector,
            nonbasic_only: false,
        }] if selector.attached_to_source()
            && selector.permanent_types == [crate::PermanentType::Land]
    ));

    let aspect = crate::compile_oracle_fixture(
        r#"{"oracle_id":"77b7277d-90a1-4774-a998-8c35c3f94e4a","name":"Aspect of Wolf","layout":"normal","mana_cost":"{1}{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +X/+Y, where X is half the number of Forests you control, rounded down, and Y is half the number of Forests you control, rounded up.","colors":["G"],"keywords":["Enchant"]}"#,
        &ruleset,
    )
    .expect("attached half-count Aura");
    assert_eq!(aspect.abilities.len(), 2);
    assert!(matches!(
        &aspect.abilities[1].ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::StaticAttachedPowerToughnessHalfControllerBasicLands {
                land_type: BasicLandType::Forest,
                ..
            }])
    ));
    assert_eq!(
        crate::decode_static_operation(&aspect.abilities[1].program),
        Ok(
            StaticOperation::ModifyAttachedPowerToughnessHalfControllerBasicLands(
                BasicLandType::Forest,
            )
        )
    );
    assert!(matches!(
        aspect.abilities[1].spec.effects.as_slice(),
        [EffectSpec::StaticAttachedPowerToughnessHalfControllerBasicLands {
            land_type: BasicLandType::Forest,
            selector,
        }] if selector.attached_to_source()
            && selector.permanent_types == [crate::PermanentType::Creature]
    ));
    assert!(
        aspect.abilities[1]
            .program
            .required_capabilities
            .contains(&vizier_rules::Capability::ControllerQuery)
    );
    assert!(
        aspect.abilities[1]
            .program
            .required_capabilities
            .contains(&vizier_rules::Capability::StateQuery)
    );
    assert_eq!(
        aspect.abilities[1]
            .program
            .operations
            .iter()
            .filter(|operation| matches!(operation, vizier_rules::Operation::CheckedDivide { .. }))
            .count(),
        2
    );
    assert!(
        !aspect.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| matches!(operation, vizier_rules::Operation::NativeCall { .. }))
    );

    let animation = crate::compile_oracle_fixture(
        r#"{"oracle_id":"2dd7a4dc-902a-4e85-8a3b-c96a898fba86","name":"Animate Artifact","layout":"normal","mana_cost":"{3}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant artifact\nAs long as enchanted artifact isn't a creature, it's an artifact creature with power and toughness each equal to its mana value.","colors":["U"],"keywords":["Enchant"]}"#,
        &ruleset,
    )
    .expect("attached artifact animation");
    assert_eq!(animation.abilities.len(), 2);
    assert!(matches!(
        &animation.abilities[1].ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::StaticAnimateNoncreatureArtifactManaValue {
                selector,
                continues_until_end_of_turn_after_source_leaves: false,
            }] if selector.attached_to_source())
    ));
    assert_eq!(
        crate::decode_static_operation(&animation.abilities[1].program),
        Ok(StaticOperation::AnimateNoncreatureArtifactManaValue {
            continues_until_end_of_turn_after_source_leaves: false,
        })
    );
    assert!(matches!(
        animation.abilities[1].spec.effects.as_slice(),
        [EffectSpec::StaticAnimateNoncreatureArtifactManaValue {
            selector,
            continues_until_end_of_turn_after_source_leaves: false,
        }]
            if selector.attached_to_source()
                && selector.permanent_types == [crate::PermanentType::Artifact]
    ));
    assert!(
        animation.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::Query {
                    kind: vizier_rules::QueryKind::ObjectManaValue,
                    ..
                }
            ))
    );
    assert!(
        animation.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::EmitContribution {
                    kind: vizier_rules::ContributionKind::AnimateNoncreatureArtifactManaValue,
                    ..
                }
            ))
    );
    assert!(
        animation.abilities[1]
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, vizier_rules::Operation::NativeCall { .. }))
    );

    let consecration = crate::compile_oracle_fixture(
        r#"{"oracle_id":"4627691c-4ed4-4add-9cc3-2e019be2f9fd","name":"Consecrate Land","layout":"normal","mana_cost":"{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nEnchanted land has indestructible and can't be enchanted by other Auras.","colors":["W"],"keywords":["Enchant","Indestructible"]}"#,
        &ruleset,
    )
    .expect("attached keyword and Aura restriction");
    assert_eq!(consecration.abilities.len(), 2);
    assert!(matches!(
        &consecration.abilities[1].ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::StaticSelectedPermanentEffects {
                selector,
                effects: selected,
            }] if selector.permanent_types == [crate::PermanentType::Land]
                && selected.as_slice() == [
                    crate::StaticPermanentEffect::GrantKeyword(crate::GrantedKeyword::Indestructible),
                    crate::StaticPermanentEffect::RestrictAuraAttachment {
                        source_attachment_exempt: true,
                        preserve_existing: false,
                    },
                ])
    ));
    assert_eq!(
        crate::decode_static_operations(&consecration.abilities[1].program),
        Ok(vec![
            StaticOperation::GrantSelectedKeyword(crate::GrantedKeyword::Indestructible),
            StaticOperation::AuraAttachmentRestriction {
                source_attachment_exempt: true,
                preserve_existing: false,
            },
        ])
    );
    assert!(matches!(
        consecration.abilities[1].spec.effects.as_slice(),
        [EffectSpec::StaticSelectedPermanentEffects {
            selector,
            effects,
        }] if selector.attached_to_source()
            && selector.permanent_types == [crate::PermanentType::Land]
            && effects.len() == 2
    ));
    assert!(
        consecration.abilities[1]
            .program
            .required_capabilities
            .is_empty()
    );
    assert!(
        consecration.abilities[1]
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, vizier_rules::Operation::NativeCall { .. }))
    );
}

#[test]
fn subtype_aura_and_attached_defender_exception_compile_without_card_identity() {
    crate::compiler_triggers::attached_combat_sacrifice::tests::destructive_urge_compiles_and_renders_without_card_dispatch();
    crate::compiler_triggers::attached_blocked_power_damage::tests::laccolith_rig_compiles_and_renders_the_complete_trigger();
    crate::compiler_triggers::attached_damage_sacrifice::tests::damaged_enchanted_creature_sacrifices_its_aura();
    crate::compiler_triggers::attached_damage_sacrifice::tests::sleep_magic_compiles_all_four_oracle_abilities();
    crate::compiler_triggers::entry_attached_power_damage::tests::attached_entry_tap_and_power_damage_uses_the_attached_source();
    crate::compiler_triggers::entry_attached_power_damage::tests::bind_the_monster_compiles_entry_damage_and_untap_restriction();
    super::enchant_player_tests::assert_enchant_player_compiles_to_player_target_and_attached_controller_selector();
    super::enchant_player_tests::assert_enchant_player_round_trips_through_rules_text();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000507","name":"Any Animated Aura","layout":"normal","mana_cost":"{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant Wall\nEnchanted Wall can attack as though it didn't have defender.","colors":["W"],"keywords":["Enchant"]}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("Wall Aura");

    assert_eq!(compiled.abilities.len(), 2);
    assert!(matches!(
        compiled.abilities[0].spec.effects.as_slice(),
        [crate::EffectSpec::AuraAttachment]
    ));
    assert!(matches!(
        compiled.abilities[0].spec.targets.as_slice(),
        [target]
            if matches!(
                &target.predicate,
                TargetSpecPredicate::PermanentSubtype(subtype) if subtype == "Wall"
            )
    ));
    assert!(matches!(
        &compiled.abilities[1].ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [
                EffectSpec::CanAttackAsThoughNoDefenderUntilEndOfTurn { selector: Some(selector) }
            ] if selector.subtypes == ["Wall"])
    ));
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[1].program),
        Ok(StaticOperation::CanAttackAsThoughNoDefender)
    );
    assert!(matches!(
        compiled.abilities[1].spec.effects.as_slice(),
        [EffectSpec::CanAttackAsThoughNoDefenderUntilEndOfTurn { selector: Some(selector) }]
            if selector.attached_to_source() && selector.subtypes == ["Wall"]
    ));

    let lure = crate::compile_oracle_fixture(
        r#"{"oracle_id":"7a7425ba-4478-4bc4-855f-abf947ea4fa2","name":"Lure","layout":"normal","mana_cost":"{1}{G}{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nAll creatures able to block enchanted creature do so.","colors":["G"],"keywords":["Enchant"]}"#,
        &ruleset,
    )
    .expect("Lure blocking requirement");
    assert_eq!(lure.abilities.len(), 2);
    assert!(matches!(
        &lure.abilities[1].ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [
                EffectSpec::StaticAttachedMustBeBlockedByAllAble { .. }
            ])
    ));
    assert_eq!(
        crate::decode_static_operation(&lure.abilities[1].program),
        Ok(StaticOperation::MustBeBlockedByAllAble)
    );
    assert!(matches!(
        lure.abilities[1].spec.effects.as_slice(),
        [EffectSpec::StaticAttachedMustBeBlockedByAllAble { selector, .. }]
            if selector.attached_to_source()
    ));
    crate::compiler_static::assert_blocking_requirement_contract();

    let instill = crate::compile_oracle_fixture(
        r#"{"oracle_id":"8695c3c1-fb4b-4429-ae33-ec186f68796b","name":"Instill Energy","layout":"normal","mana_cost":"{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature can attack as though it had haste.\n{0}: Untap enchanted creature. Activate only during your turn and only once each turn.","colors":["G"],"keywords":["Enchant"]}"#,
        &ruleset,
    )
    .expect("Instill Energy abilities");
    assert_eq!(instill.abilities.len(), 3);
    assert!(matches!(
        &instill.abilities[1].ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [
                EffectSpec::StaticAttachedCanAttackAsThoughHaste { .. }
            ])
    ));
    assert_eq!(
        crate::decode_static_operation(&instill.abilities[1].program),
        Ok(StaticOperation::CanAttackAsThoughHaste)
    );
    assert!(matches!(
        instill.abilities[1].spec.effects.as_slice(),
        [EffectSpec::StaticAttachedCanAttackAsThoughHaste {
            selector,
            unless_entered_this_turn: false,
        }]
            if selector.attached_to_source()
                && selector.permanent_types == [crate::PermanentType::Creature]
    ));
    assert!(matches!(
        &instill.abilities[2].ast,
        AbilityAst::ActivatedEffects { activation, effects, .. }
            if !activation.taps_source
                && activation.mana_cost.as_ref().is_some_and(|cost| cost.symbols.is_empty())
                && activation.timing == crate::ActivationTiming::ControllerTurn
                && activation.tracking == crate::ActivationTracking::OnceEachTurn
                && matches!(effects.as_slice(), [EffectSpec::SetTapped {
                    tapped: false,
                    recipient: crate::EffectRecipient::AttachedObject,
                }])
    ));
    let activation = instill.abilities[2]
        .spec
        .activation
        .as_ref()
        .expect("activated ability metadata");
    assert_eq!(activation.timing, crate::ActivationTiming::ControllerTurn);
    assert_eq!(activation.tracking, crate::ActivationTracking::OnceEachTurn);
    assert!(matches!(
        instill.abilities[2].spec.effects.as_slice(),
        [EffectSpec::SetTapped {
            tapped: false,
            recipient: crate::EffectRecipient::AttachedObject,
        }]
    ));
}
