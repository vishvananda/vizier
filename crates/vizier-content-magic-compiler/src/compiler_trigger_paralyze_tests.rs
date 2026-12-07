//! Paralyze's tap, untap payment and decaying counter compile from typed clauses.
use super::*;

pub(super) fn paralyze_clauses_compile_without_card_identity_dispatch() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000097","name":"Any Binding Aura","layout":"normal","mana_cost":"{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhen this Aura enters, tap enchanted creature.\nEnchanted creature doesn't untap during its controller's untap step.\nAt the beginning of the upkeep of enchanted creature's controller, that player may pay {4}. If the player does, untap the creature."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("binding Aura");

    assert_eq!(compiled.abilities.len(), 4);
    assert!(matches!(
        &compiled.abilities[1].ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::SetTapped {
                tapped: true,
                recipient: crate::EffectRecipient::AttachedObject,
            }])
    ));
    assert!(matches!(
        &compiled.abilities[2].ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::StaticUntapRestriction(
                crate::UntapRestrictionSubject::AttachedObject,
            )])
    ));
    assert!(matches!(
        &compiled.abilities[3].ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::SetTapped {
                tapped: false,
                recipient: crate::EffectRecipient::AttachedObject,
            }])
    ));
    let payment = compiled.abilities[3]
        .spec
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.resolution_payment.as_ref())
        .expect("resolution payment");
    assert_eq!(payment.payer, crate::TriggerPlayer::ActivePlayer);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
    assert!(matches!(
        &payment.cost,
        crate::ResolutionPaymentCostSpec::Fixed(mana_cost)
            if mana_cost.symbols == [crate::ManaSymbol::Generic(4)]
    ));
    assert!(compiled.abilities[3].spec.uses_attached_object());

    let decaying_aura = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000099","name":"Any Decaying Aura","layout":"normal","mana_cost":"{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +3/+3.\nAt the beginning of the upkeep of enchanted creature's controller, put a -1/-1 counter on that creature."}"#,
        &ruleset,
    )
    .expect("attached-controller counter trigger");
    let counter_ability = decaying_aura.abilities.last().expect("counter ability");
    assert!(matches!(
        counter_ability.spec.effects.as_slice(),
        [crate::EffectSpec::Primitive(
            crate::EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(crate::CounterKind::MinusOneMinusOne),
                amount: crate::CounterChangeAmount::Fixed(1),
                recipient: crate::EffectRecipient::AttachedObject,
            }
        )]
    ));
    assert_eq!(
        counter_ability
            .spec
            .trigger
            .as_ref()
            .expect("trigger metadata")
            .controller_scope,
        crate::TriggerControllerScope::AttachedController
    );
    assert!(counter_ability.spec.uses_attached_object());
    assert!(counter_ability.program.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::CounterChange,
                ..
            }
        )
    }));

    let unsupported_counter = source.replace(
        "that player may pay {4}. If the player does, untap the creature.",
        "put a charge counter on that creature.",
    );
    assert!(crate::compile_oracle_fixture(&unsupported_counter, &ruleset).is_err());

    let earthbind = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000098","name":"Any Flying Bind","layout":"normal","mana_cost":"{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhen this Aura enters, if enchanted creature has flying, this Aura deals 2 damage to that creature and this Aura gains \"Enchanted creature loses flying.\""}"#,
        &ruleset,
    )
    .expect("conditional flying Aura");
    assert!(matches!(
        &earthbind.abilities[1].ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [
                EffectSpec::Primitive(crate::EffectPrimitive::DealDamage { kind: (),
                    amount: NumberExpr::Constant(2),
                    recipient: crate::EffectRecipient::AttachedObject,
                }),
                EffectSpec::RemoveKeywordFromAttachedWhileSource {
                    keyword: crate::GrantedKeyword::Flying,
                },
            ])
    ));
    assert!(matches!(
        earthbind.abilities[1]
            .spec
            .trigger
            .as_ref()
            .and_then(|trigger| trigger.intervening_condition.as_ref()),
        Some(crate::TriggerConditionSpec::AttachedObjectHasKeyword {
            keyword: crate::GrantedKeyword::Flying,
        })
    ));
    assert!(earthbind.abilities[1].spec.uses_attached_object());
    assert!(matches!(
        earthbind.abilities[1].program.operations.as_slice(),
        [
            vizier_rules::Operation::ConstInt { value: 2, .. },
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Damage,
                ..
            },
            vizier_rules::Operation::ConstInt { value: 1, .. },
            vizier_rules::Operation::Capture {
                capture_tag: crate::compiler_continuous_effect::SOURCE_ATTACHMENT_KEYWORD_CAPTURE,
                ..
            },
            vizier_rules::Operation::ConstDuration {
                value: vizier_rules::DurationKind::WhileSource,
                ..
            },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateContinuousEffect,
                ..
            },
            vizier_rules::Operation::Return,
        ]
    ));
    assert_eq!(
        earthbind.abilities[1]
            .program
            .parameters
            .iter()
            .map(|parameter| parameter.value_type)
            .collect::<Vec<_>>(),
        [
            vizier_rules::ValueType::Target,
            vizier_rules::ValueType::Ability
        ]
    );
    assert!(matches!(
        earthbind.abilities[1]
            .continuous_programs
            .as_slice(),
        [program]
            if crate::decode_static_operation(program)
                == Ok(crate::StaticOperation::RemoveCapturedKeywordFromSourceAttachment {
                    keyword_capture:
                        crate::compiler_continuous_effect::SOURCE_ATTACHMENT_KEYWORD_CAPTURE,
                })
    ));
}
