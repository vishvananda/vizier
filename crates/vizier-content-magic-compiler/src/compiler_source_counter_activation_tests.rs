use vizier_rules::{ActionKind, Operation};

use crate::{
    EffectDuration, EffectRecipient, EffectSpec, GrantedKeyword, TargetSpecPredicate,
    default_ruleset,
};

pub(super) fn assert_counter_abilities_compile_to_typed_entry_change_and_mana_programs() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000253","name":"Generic Iceberg","layout":"normal","type_line":"Enchantment","oracle_text":"This enchantment enters with X ice counters on it.\n{3}: Put an ice counter on this enchantment.\nRemove an ice counter from this enchantment: Add {C}."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("ice counter abilities");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked counter ruleset");
    crate::build_catalog(vec![compiled.clone()], &linked).expect("entry counter catalog");

    let oil_source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000187","name":"Generic Oil Counter Ambassador","layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Soldier","oracle_text":"This creature enters with an oil counter on it.\n{1}, Remove an oil counter from this creature: This creature gains indestructible until end of turn.","power":"3","toughness":"1"}"#;
    let oil_ambassador =
        crate::compile_oracle_fixture(oil_source, &ruleset).expect("oil counter clauses");
    let oil_linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&oil_ambassador))
        .expect("linked oil counter ruleset");
    let oil_catalog =
        crate::build_catalog(vec![oil_ambassador], &oil_linked).expect("oil counter catalog");
    let oil_text = crate::RulesTextRenderer::new(&oil_catalog, crate::ReminderPolicy::None)
        .render_card(oil_catalog.cards[0].id);
    assert!(oil_text.is_complete(), "{:?}", oil_text.errors);
    assert_eq!(
        oil_text
            .plain_text(&oil_catalog)
            .expect("oil counter rules text"),
        "This creature enters with an oil counter on it.\n{1}, Remove an oil counter from this creature: This creature gains indestructible until end of turn."
    );

    let entry = compiled
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                ability.spec.effects.as_slice(),
                [EffectSpec::EntersWithVariableCounters {
                    counter: crate::CounterKind::Ice,
                }]
            )
        })
        .expect("entry counter ability");
    assert!(entry.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::PutEntryCounters,
            ..
        }
    )));

    let placement = compiled
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                ability.spec.effects.as_slice(),
                [EffectSpec::ChangeSourceCounters {
                    counter: crate::CounterKind::Ice,
                    amount: crate::ResolutionNumberExpression::Constant(1),
                    maximum: None,
                }]
            )
        })
        .expect("counter placement ability");
    assert_eq!(
        placement
            .spec
            .activation
            .as_ref()
            .expect("placement activation")
            .mana_cost,
        Some(crate::ManaCostExpr {
            symbols: vec![crate::ManaSymbol::Generic(3)],
        })
    );
    assert!(
        placement
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::CounterChange,
                    ..
                }
            ))
    );

    let mana = compiled
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                ability.spec.effects.as_slice(),
                [crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
                    choices,
                    recipient: crate::ResourceRecipient::ActivatingPlayer,
                    stored_kind: None,
                    dynamic_count: None,
                    validation: false,
                })] if choices.as_slice() == [vec![crate::ManaColor::Colorless]]
            )
        })
        .expect("counter mana ability");
    assert_eq!(
        mana.spec
            .activation
            .as_ref()
            .expect("mana activation")
            .source_counter_cost,
        Some(crate::SourceCounterCostSpec {
            counter: crate::CounterKind::Ice,
            count: 1,
        })
    );
    assert!(
        mana.spec
            .activation
            .as_ref()
            .expect("mana activation")
            .mana_ability
    );
    assert!(mana.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::AddResource,
            ..
        }
    )));
}

pub(super) fn assert_delayed_spell_cast_counter_activation_uses_typed_links() {
    use crate::{ReminderPolicy, RulesTextRenderer};

    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000254","name":"Generic Mountain Titan","layout":"normal","mana_cost":"{4}{R}{R}","type_line":"Creature — Giant","oracle_text":"{1}{R}{R}: Until end of turn, whenever you cast a black spell, put a +1/+1 counter on this creature.","power":"3","toughness":"3"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("delayed spell-cast counter");
    let primary = compiled
        .abilities
        .iter()
        .find(|ability| {
            ability
                .link
                .is_some_and(|link| link.role == crate::AbilityLinkRole::LinkedReference)
        })
        .expect("primary delayed ability");
    assert_eq!(
        primary.spec.duration,
        Some(crate::EffectDuration::UntilEndOfTurn)
    );
    assert!(matches!(
        primary.spec.effects.as_slice(),
        [EffectSpec::CreateDelayedZoneChangeTrigger {
            event: crate::DelayedObjectEvent::SpellCast {
                controller_scope: crate::TriggerControllerScope::SourceController,
                object_filter,
            },
            subject: EffectRecipient::Source,
            effect,
        }] if **object_filter == TargetSpecPredicate::SpellColor(crate::ManaColor::Black)
            && matches!(effect.as_ref(), EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters{ optional: false,
            counter: Some(crate::CounterKind::PlusOnePlusOne),
            amount: crate::CounterChangeAmount::Fixed(1),
            recipient: EffectRecipient::Source,
        }))
    ));
    assert!(primary.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            ..
        }
    )));

    let linked = compiled
        .abilities
        .iter()
        .find(|ability| {
            ability.link.is_some_and(|link| {
                link.group == primary.link.expect("primary link").group
                    && link.role == crate::AbilityLinkRole::Pair
            })
        })
        .expect("linked delayed trigger");
    let trigger = linked.spec.trigger.as_ref().expect("spell-cast trigger");
    assert_eq!(trigger.event, crate::TriggerEventKind::SpellCast);
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert_eq!(
        trigger.object_filter,
        Some(TargetSpecPredicate::SpellColor(crate::ManaColor::Black))
    );
    assert!(matches!(
        linked.spec.effects.as_slice(),
        [EffectSpec::Primitive(
            crate::EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(crate::CounterKind::PlusOnePlusOne),
                amount: crate::CounterChangeAmount::Fixed(1),
                recipient: EffectRecipient::Source,
            }
        )]
    ));
    assert!(linked.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::CounterChange,
            ..
        }
    )));

    let linked_ruleset = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
    let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("rendered delayed spell-cast counter");
    assert_eq!(
        rendered,
        "{1}{R}{R}: Until end of turn, whenever you cast a black spell, put a +1/+1 counter on this creature."
    );
}

pub(super) fn assert_self_first_strike_activation_compiles_to_temporary_characteristics() {
    let ruleset = default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000468","name":"Generic First Strike Knight","layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Knight","oracle_text":"{W}: This creature gains first strike until end of turn.","power":"2","toughness":"1"}"#,
        &ruleset,
    )
    .expect("self first strike activation");

    assert!(matches!(
        card.abilities[0].spec.effects.as_slice(),
        [EffectSpec::GrantKeyword {
            keyword: GrantedKeyword::FirstStrike,
            recipient: EffectRecipient::Source,
        }]
    ));
    assert_eq!(
        card.abilities[0].spec.duration,
        Some(EffectDuration::UntilEndOfTurn)
    );
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::CreateContinuousEffect,
                        ..
                    }
                )
            })
    );
}

pub(super) fn assert_spore_counter_creature_compiles_token_and_saproling_costs() {
    use crate::{ReminderPolicy, RulesTextRenderer};

    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000256","name":"Generic Spore Devourer","layout":"normal","mana_cost":"{3}{G}","type_line":"Creature — Fungus","oracle_text":"At the beginning of your upkeep, put a spore counter on this creature.\nRemove three spore counters from this creature: Create a 1/1 green Saproling creature token.\nSacrifice a Saproling: This creature gets +1/+2 until end of turn.","power":"2","toughness":"2"}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("spore counter creature");

    let upkeep = compiled
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                ability.spec.effects.as_slice(),
                [EffectSpec::ChangeSourceCounters {
                    counter: crate::CounterKind::Spore,
                    amount: crate::ResolutionNumberExpression::Constant(1),
                    maximum: None,
                }]
            )
        })
        .expect("spore upkeep trigger");
    assert_eq!(
        upkeep
            .spec
            .trigger
            .as_ref()
            .and_then(|trigger| trigger.step),
        Some(crate::TriggerStep::Upkeep)
    );

    let token = compiled
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                ability.spec.effects.as_slice(),
                [EffectSpec::CreateToken {
                    count: crate::ResolutionNumberExpression::Constant(1),
                    token,
                }] if token.name == "Saproling Token"
                    && token.colors == [crate::ManaColor::Green]
                    && token.permanent_types == [crate::PermanentType::Creature]
                    && token.subtypes == ["Saproling"]
                    && token.power == 1
                    && token.toughness == 1
            )
        })
        .expect("Saproling token activation");
    assert_eq!(
        token
            .spec
            .activation
            .as_ref()
            .expect("token activation")
            .source_counter_cost,
        Some(crate::SourceCounterCostSpec {
            counter: crate::CounterKind::Spore,
            count: 3,
        })
    );
    assert!(token.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::CreateToken,
            ..
        }
    )));

    let pump = compiled
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                ability.spec.effects.as_slice(),
                [EffectSpec::Pump {
                    power: crate::NumberExpr::Constant(1),
                    toughness: crate::NumberExpr::Constant(2),
                    recipient: EffectRecipient::Source,
                }]
            )
        })
        .expect("Saproling sacrifice pump");
    assert_eq!(
        pump.spec.additional_costs,
        [crate::AdditionalCostSpec::Sacrifice(
            TargetSpecPredicate::PermanentSubtype("Saproling".to_owned())
        )]
    );
    assert_eq!(pump.spec.duration, Some(EffectDuration::UntilEndOfTurn));

    let linked_ruleset = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
    let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("rendered spore counter creature");
    assert_eq!(
        rendered,
        "At the beginning of your upkeep, put a spore counter on this creature.\nRemove three spore counters from this creature: Create a 1/1 green Saproling creature token.\nSacrifice a Saproling: This creature gets +1/+2 until end of turn."
    );
    assert_activated_modal_life_gain_and_prevention_round_trip();
    assert_delayed_life_gain_activation_with_source_sacrifice_round_trip();
}

fn assert_activated_modal_life_gain_and_prevention_round_trip() {
    use crate::{ReminderPolicy, RulesTextRenderer};

    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000257","name":"Generic Restoration Balm","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{1}, {T}, Sacrifice this artifact: Choose one —\n• You gain 2 life.\n• Prevent the next 2 damage that would be dealt to any target this turn."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("activated modal prevention");
    let ability = &compiled.abilities[0].spec;
    assert!(ability.activation.as_ref().is_some_and(|activation| {
        activation.taps_source
            && activation
                .mana_cost
                .as_ref()
                .is_some_and(|cost| cost.symbols == [crate::ManaSymbol::Generic(1)])
    }));
    assert!(matches!(
        ability
            .mode_choice
            .as_ref()
            .map(|choice| choice.modes[0].targets.as_slice()),
        Some([])
    ));
    let linked_ruleset = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
    let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("rendered activated modal prevention");
    assert_eq!(
        rendered,
        "{1}, {T}, Sacrifice this artifact: Choose one —\n• You gain 2 life.\n• Prevent the next 2 damage that would be dealt to any target this turn."
    );
}

fn assert_delayed_life_gain_activation_with_source_sacrifice_round_trip() {
    use crate::{ReminderPolicy, RulesTextRenderer};

    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000258","name":"Generic Delayed Cone","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{T}, Sacrifice this artifact: This turn, when target creature you control attacks and isn't blocked, you may gain life equal to its power. If you do, it assigns no combat damage this turn."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("delayed life gain activation");
    assert!(
        compiled.abilities[0]
            .spec
            .activation
            .as_ref()
            .is_some_and(|activation| activation.taps_source)
    );
    let linked_ruleset = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
    let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("rendered delayed life gain activation");
    assert_eq!(
        rendered,
        "{T}, Sacrifice this artifact: This turn, when target creature you control attacks and isn't blocked, you may gain life equal to its power. If you do, it assigns no combat damage this turn."
    );
}
