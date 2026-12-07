use vizier_rules::{Operation, SelectorKind};

use crate::{
    AbilityAst, AbilityTrait, CoverageStatus, EffectRecipient, EffectSpec, ManaColor, NumberExpr,
    PermanentSetColor, PermanentType, ReminderPolicy, RulesTextRenderer, TargetSpecPredicate,
    audit_oracle_fixtures, build_catalog, compile_json_line, default_ruleset, ruleset_for_cards,
};

fn compile(source: &str) -> crate::CompiledCard {
    let ruleset = default_ruleset().expect("ruleset");
    compile_json_line(source, &ruleset).expect("DRK capability card")
}

fn assert_rendered(source: &str, expected: &str) {
    let card = compile(source);
    assert_eq!(card.coverage.status, CoverageStatus::Parsed);
    assert!(card.abilities.iter().all(|ability| {
        !ability
            .program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::NativeCall { .. }))
    }));
    let base_ruleset = default_ruleset().expect("ruleset");
    let card_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&card)).expect("card ruleset");
    let catalog = build_catalog(vec![card], &card_ruleset).expect("card catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).expect("rules text"), expected);
}

pub(crate) fn drk_temporary_object_sets_preserve_global_and_nonwhite_scope() {
    let holy_light = compile(
        r#"{"oracle_id":"8f7dd328-b367-4546-ba79-1efc1e97f2ab","name":"Holy Light","layout":"normal","mana_cost":"{2}{W}","type_line":"Instant","oracle_text":"Nonwhite creatures get -1/-1 until end of turn."}"#,
    );
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
            changes:
                crate::CharacteristicValues {
                    values: [NumberExpr::Constant(-1), NumberExpr::Constant(-1)],
                    keys: std::marker::PhantomData,
                },
            selection:
                crate::MagicCharacteristicSetSelection {
                    selector: Some(selector),
                    ..
                },
            ..
        }),
    ] = holy_light.abilities[0].spec.effects.as_slice()
    else {
        panic!("Holy Light object-set pump")
    };
    assert_eq!(
        selector.color,
        Some(PermanentSetColor::Constant(ManaColor::White))
    );
    assert!(selector.color_negated);
    assert_eq!(selector.controller, None);

    let marsh_gas = compile(
        r#"{"oracle_id":"08ae9f91-48c8-4721-a82d-063defc1b727","name":"Marsh Gas","layout":"normal","mana_cost":"{B}","type_line":"Instant","oracle_text":"All creatures get -2/-0 until end of turn."}"#,
    );
    assert!(matches!(
        marsh_gas.abilities[0].spec.effects.as_slice(),
        [EffectSpec::Primitive(
            crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                changes: crate::CharacteristicValues {
                    values: [NumberExpr::Constant(-2), NumberExpr::Constant(0)],
                    keys: std::marker::PhantomData
                },
                selection: crate::MagicCharacteristicSetSelection { selector: None, .. },
                ..
            }
        )]
    ));

    assert_rendered(
        r#"{"oracle_id":"8f7dd328-b367-4546-ba79-1efc1e97f2ab","name":"Holy Light","layout":"normal","mana_cost":"{2}{W}","type_line":"Instant","oracle_text":"Nonwhite creatures get -1/-1 until end of turn."}"#,
        "Nonwhite creatures get -1/-1 until end of turn.",
    );
    assert_rendered(
        r#"{"oracle_id":"08ae9f91-48c8-4721-a82d-063defc1b727","name":"Marsh Gas","layout":"normal","mana_cost":"{B}","type_line":"Instant","oracle_text":"All creatures get -2/-0 until end of turn."}"#,
        "All creatures get -2/-0 until end of turn.",
    );
}

pub(crate) fn drk_tap_spells_preserve_global_color_and_chosen_x_targets() {
    let riptide = compile(
        r#"{"oracle_id":"b4541f38-23c1-4f51-a35b-0b222cdaed2c","name":"Riptide","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Tap all blue creatures."}"#,
    );
    let AbilityAst::SpellEffects(spell) = &riptide.abilities[0].ast else {
        panic!("Riptide spell AST")
    };
    let [
        EffectSpec::SetChosenObjectsTapped {
            tapped: Some(true),
            selector: Some(selector),
            ..
        },
    ] = spell.effects.as_slice()
    else {
        panic!("Riptide object-set tap")
    };
    assert_eq!(
        selector.color,
        Some(PermanentSetColor::Constant(ManaColor::Blue))
    );
    assert_eq!(selector.controller, None);
    assert_eq!(selector.permanent_types, [PermanentType::Creature]);

    let word = compile(
        r#"{"oracle_id":"8bbc9f21-2b4d-4d03-aef1-f5bf0b79257c","name":"Word of Binding","layout":"normal","mana_cost":"{X}{B}{B}","type_line":"Sorcery","oracle_text":"Tap X target creatures."}"#,
    );
    assert!(matches!(
        word.abilities[0].spec.targets.as_slice(),
        [target]
            if target.count_binding == crate::TargetCountBinding::ExactlyChosenX
                && target.minimum == 0
                && target.maximum == vizier_rules::MAXIMUM_BOUNDED_ITEMS
                && target.distinct
                && matches!(target.predicate, TargetSpecPredicate::PermanentTypes(ref types) if types == &[PermanentType::Creature])
    ));
    assert!(matches!(
        word.abilities[0].spec.effects.as_slice(),
        [EffectSpec::SetTapped {
            tapped: true,
            recipient: EffectRecipient::AnnouncedTargets,
        }]
    ));
    assert!(
        word.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::Select {
                        selector: SelectorKind::LegalTargets,
                        ..
                    }
                )
            })
    );

    assert_rendered(
        r#"{"oracle_id":"b4541f38-23c1-4f51-a35b-0b222cdaed2c","name":"Riptide","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Tap all blue creatures."}"#,
        "Tap all blue creatures.",
    );
    assert_rendered(
        r#"{"oracle_id":"8bbc9f21-2b4d-4d03-aef1-f5bf0b79257c","name":"Word of Binding","layout":"normal","mana_cost":"{X}{B}{B}","type_line":"Sorcery","oracle_text":"Tap X target creatures."}"#,
        "Tap X target creatures.",
    );

    let ruleset = default_ruleset().expect("ruleset");
    let near_miss = r#"{"oracle_id":"b4541f38-23c1-4f51-a35b-0b222cdaed2c","name":"Riptide","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Tap all blue creatures you control."}"#;
    assert_eq!(
        audit_oracle_fixtures(near_miss, &ruleset).cards[0].status,
        CoverageStatus::Unsupported
    );

    let base_ruleset = ruleset;
    let card_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&word)).expect("word ruleset");
    let catalog = build_catalog(vec![word], &card_ruleset).expect("word catalog");
    assert!(
        catalog.abilities[0]
            .traits
            .contains(&AbilityTrait::TargetsEqualChosenX)
    );
}
