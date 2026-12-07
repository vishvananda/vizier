use vizier_rules::{ActionKind, ObjectRelationKind, Operation};

use crate::{
    AbilityAst, AdditionalCostSpec, EffectRecipient, EffectSpec, ManaColor, ManaKind, ManaSymbol,
    NumberExpr, PermanentType, ResolutionPaymentCostSpec, TargetSpecPredicate, compile_json_line,
    default_ruleset,
};

pub(crate) fn assert_musician_grant() {
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-0000000001f2","name":"Musician","layout":"normal","mana_cost":"{2}{U}","type_line":"Creature — Human Wizard","oracle_text":"Cumulative upkeep {1} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\n{T}: Put a music counter on target creature. If it doesn't have \"At the beginning of your upkeep, destroy this creature unless you pay {1} for each music counter on it,\" it gains that ability.","power":"1","toughness":"3","colors":["U"]}"#;
    let compiled =
        compile_json_line(source, &default_ruleset().expect("ruleset")).expect("Musician compiles");
    let activation = compiled
        .abilities
        .iter()
        .find(|ability| matches!(ability.ast, AbilityAst::ActivatedEffects { .. }))
        .expect("Musician activation");
    assert!(matches!(
        activation.spec.effects.as_slice(),
        [
            EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters{ optional: false,
                counter: Some(crate::CounterKind::Music),
                amount: crate::CounterChangeAmount::Fixed(1),
                recipient: EffectRecipient::Target,
            }),
            EffectSpec::GiveAbility {
                recipient: EffectRecipient::Target,
                granted_ability_ordinal,
                ..
            }
        ] if *granted_ability_ordinal == u32::MAX - activation.ordinal
    ));
    assert!(
        activation
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    ..
                }
            ))
    );
    let granted = compiled
        .abilities
        .iter()
        .find(|ability| ability.ordinal == u32::MAX - activation.ordinal)
        .expect("hidden granted ability");
    assert!(matches!(
        granted.spec.effects.as_slice(),
        [EffectSpec::DestroyObject {
            recipient: EffectRecipient::Source,
            regeneration_allowed: true,
        }]
    ));
    let payment = granted
        .spec
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.resolution_payment.as_ref())
        .expect("granted upkeep payment");
    assert!(matches!(
        payment.cost,
        ResolutionPaymentCostSpec::PerSourceCounter {
            counter: crate::CounterKind::Music,
            ..
        }
    ));
    assert!(payment.preparation_effects.is_empty());
    assert!(payment.alternate_effects.is_empty());
}

pub(crate) fn assert_mesmeric_discard() {
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-0000000001f3","name":"Mesmeric Trance","layout":"normal","mana_cost":"{1}{U}{U}","type_line":"Enchantment","oracle_text":"Cumulative upkeep {1} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\n{U}, Discard a card: Draw a card."}"#;
    let compiled = compile_json_line(source, &default_ruleset().expect("ruleset"))
        .expect("Mesmeric Trance compiles");
    let activation = compiled
        .abilities
        .iter()
        .find(|ability| matches!(ability.ast, AbilityAst::ActivatedEffects { .. }))
        .expect("Mesmeric Trance activation");
    assert_eq!(
        activation.spec.additional_costs,
        [AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::DiscardChosenCard
        )]
    );
    assert_eq!(
        activation
            .spec
            .activation
            .as_ref()
            .expect("activation cost")
            .mana_cost
            .as_ref()
            .expect("blue activation cost")
            .symbols,
        [ManaSymbol::Kind(ManaKind::Blue)]
    );
    assert!(matches!(
        activation.spec.effects.as_slice(),
        [EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: NumberExpr::Constant(1),
            recipient: EffectRecipient::AbilityController,
        })]
    ));
}

pub(crate) fn assert_dreams_return() {
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-0000000001f4","name":"Dreams of the Dead","layout":"normal","mana_cost":"{3}{U}","type_line":"Enchantment","oracle_text":"{1}{U}: Return target white or black creature card from your graveyard to the battlefield. That creature gains \"Cumulative upkeep {2}.\" If the creature would leave the battlefield, exile it instead of putting it anywhere else."}"#;
    let compiled = compile_json_line(source, &default_ruleset().expect("ruleset"))
        .expect("Dreams of the Dead compiles");
    let ability = &compiled.abilities[0];
    assert!(matches!(
        ability.spec.targets.as_slice(),
        [crate::TargetSpec {
            predicate: TargetSpecPredicate::SourceControllerZoneCardsWithColors {
                zone: crate::AbilityZone::Graveyard,
                card_types,
                colors,
            },
            ..
        }] if card_types == &[PermanentType::Creature]
            && colors == &[ManaColor::White, ManaColor::Black]
    ));
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(movement))] if movement.exile_on_departure
            && movement.granted.as_ref().is_some_and(|granted| granted.ordinal == u32::MAX - ability.ordinal)
    ));
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::CounteredObjectRelocation,
            inputs,
            ..
        } if inputs.len() == 10
    )));
    let granted = compiled
        .abilities
        .iter()
        .find(|candidate| candidate.ordinal == u32::MAX - ability.ordinal)
        .expect("granted upkeep ability");
    assert!(granted.payment_preparation_program.is_some());
    assert!(matches!(
        granted.spec.trigger.as_ref(),
        Some(trigger) if matches!(
            trigger.resolution_payment.as_ref().map(|payment| &payment.cost),
            Some(ResolutionPaymentCostSpec::PerSourceCounter {
                counter: crate::CounterKind::Age,
                ..
            })
        )
    ));
}

pub(crate) fn assert_mystic_might_aura() {
    let source = r#"{"oracle_id":"967eca77-d273-4fc6-97d1-df7d8cc6ff59","name":"Mystic Might","layout":"normal","mana_cost":"{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant land you control\nCumulative upkeep {1}{U} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nEnchanted land has \"{T}: Target creature gets +2/+2 until end of turn.\"","colors":["U"],"keywords":["Enchant","Cumulative upkeep"]}"#;
    let compiled = compile_json_line(source, &default_ruleset().expect("ruleset"))
        .expect("Mystic Might compiles");
    let base_ruleset = default_ruleset().expect("ruleset");
    let linked_ruleset = crate::ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled))
        .expect("Mystic Might ruleset");
    let catalog = crate::build_catalog(vec![compiled.clone()], &linked_ruleset)
        .expect("Mystic Might catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered
            .plain_text(&catalog)
            .expect("Mystic Might rules text"),
        "Enchant land you control\nCumulative upkeep {1}{U}\nEnchanted land has \"{T}: Target creature gets +2/+2 until end of turn.\""
    );
    assert_eq!(compiled.abilities.len(), 4);
    assert!(matches!(
        compiled.abilities[0].spec.targets.as_slice(),
        [target]
            if matches!(
                &target.predicate,
                TargetSpecPredicate::SourceControllerPermanentTypes(types)
                    if types == &[PermanentType::Land]
            )
    ));
    assert_eq!(
        compiled.abilities[0].spec.effects,
        [EffectSpec::AuraAttachment]
    );
    let grant = compiled
        .abilities
        .iter()
        .find(|ability| matches!(ability.ast, AbilityAst::StaticGrantAbility { .. }))
        .expect("Mystic Might land ability");
    assert!(matches!(
        grant.spec.effects.as_slice(),
        [EffectSpec::StaticGrantAbility { .. }]
    ));
}

pub(crate) fn assert_ice_cards_render() {
    let sources = [
        r#"{"oracle_id":"025939a0-424a-41bf-8fc9-2ef9ea5485f7","name":"Fire Covenant","layout":"normal","mana_cost":"{1}{B}{R}","type_line":"Instant","oracle_text":"As an additional cost to cast this spell, pay X life.\nFire Covenant deals X damage divided as you choose among any number of target creatures."}"#,
        r#"{"oracle_id":"333809cb-e196-45f2-8a67-31374438e56e","name":"Fiery Justice","layout":"normal","mana_cost":"{R}{G}{W}","type_line":"Sorcery","oracle_text":"Fiery Justice deals 5 damage divided as you choose among any number of targets. Target opponent gains 5 life."}"#,
        r#"{"oracle_id":"d2110083-b30f-43f1-9352-7536f5e19d3c","name":"Meteor Shower","layout":"normal","mana_cost":"{X}{X}{R}","type_line":"Sorcery","oracle_text":"Meteor Shower deals X plus 1 damage divided as you choose among any number of targets."}"#,
        r#"{"oracle_id":"ce936736-915f-44bb-a709-b3bdcf90a3be","name":"Orcish Squatters","layout":"normal","mana_cost":"{4}{R}","type_line":"Creature — Orc","oracle_text":"Whenever this creature attacks and isn't blocked, you may gain control of target land defending player controls for as long as you control this creature. If you do, this creature assigns no combat damage this turn.","power":"2","toughness":"3"}"#,
    ];
    let expected = [
        "As an additional cost to cast this spell, pay X life.\nFire Covenant deals X damage divided as you choose among any number of target creatures.",
        "Fiery Justice deals 5 damage divided as you choose among any number of targets. Target opponent gains 5 life.",
        "Whenever this creature attacks and isn't blocked, you may gain control of target land defending player controls for as long as you control this creature. If you do, this creature assigns no combat damage this turn.",
        "Meteor Shower deals X plus 1 damage divided as you choose among any number of targets.",
    ];
    let base_ruleset = default_ruleset().expect("ICE ruleset");
    let compiled =
        sources.map(|source| compile_json_line(source, &base_ruleset).expect("ICE card compiles"));
    let linked_ruleset =
        crate::ruleset_for_cards(&base_ruleset, &compiled).expect("ICE ruleset links");
    let catalog =
        crate::build_catalog(compiled.into_iter().collect(), &linked_ruleset).expect("ICE catalog");
    let renderer = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None);
    for (card, expected) in catalog.cards.iter().zip(expected) {
        let report = renderer.render_card(card.id);
        assert!(
            report.is_complete(),
            "{}: {:?}",
            card.oracle_id,
            report.errors
        );
        assert_eq!(
            report.plain_text(&catalog).expect("ICE rules text"),
            expected,
            "{} rules text",
            card.oracle_id
        );
    }
}

pub(crate) fn assert_assigned_ice_cards_compile_from_oracle_text() {
    let ruleset = default_ruleset().expect("ruleset");
    for source in [
        r#"{"oracle_id":"a1c50bd1-120d-44ac-af20-13a90fc991e6","name":"Seraph","layout":"normal","mana_cost":"{6}{W}","type_line":"Creature — Angel","oracle_text":"Flying\nWhenever a creature dealt damage by this creature this turn dies, put that card onto the battlefield under your control at the beginning of the next end step. Sacrifice the creature when you lose control of this creature.","power":"4","toughness":"4","keywords":["Flying"]}"#,
        r#"{"oracle_id":"a86e7de8-8448-406c-b162-22c62bdc3813","name":"Monsoon","layout":"normal","mana_cost":"{2}{R}{G}","type_line":"Enchantment","oracle_text":"At the beginning of each player's end step, tap all untapped Islands that player controls and this enchantment deals X damage to the player, where X is the number of Islands tapped this way."}"#,
        r#"{"oracle_id":"e26f7a58-18ae-432b-bc3f-c410512eb6bf","name":"Mind Whip","layout":"normal","mana_cost":"{2}{B}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nAt the beginning of the upkeep of enchanted creature's controller, that player may pay {3}. If they don't, this Aura deals 2 damage to that player and you tap that creature.","keywords":["Enchant"]}"#,
        r#"{"oracle_id":"b3a479d4-3e36-496b-abf8-b83231628d76","name":"Gaze of Pain","layout":"normal","mana_cost":"{1}{B}","type_line":"Sorcery","oracle_text":"Until end of turn, whenever a creature you control attacks and isn't blocked, you may choose to have it deal damage equal to its power to a target creature. If you do, it assigns no combat damage this turn."}"#,
    ] {
        compile_json_line(source, &ruleset).expect("assigned ICE card compiles");
    }
    assert_seraph_arms_control_loss_sacrifice(&ruleset);
    assert_gaze_of_pain_shields_its_attacker(&ruleset);
    assert_end_of_combat_combat_relations(&ruleset);
}

/// The ICE combat cards share end-of-combat timing, but retain their distinct
/// target, linked-destruction, and counter-backed untap contracts.
fn assert_end_of_combat_combat_relations(ruleset: &vizier_rules::Ruleset) {
    let dread_wight_text = "At end of combat, put a paralyzation counter on each creature blocking or blocked by this creature and tap those creatures. Each of those creatures doesn't untap during its controller's untap step for as long as it has a paralyzation counter on it. Each of those creatures gains \"{4}: Remove a paralyzation counter from this creature.\"";
    let dread_wight = compile_json_line(
        &serde_json::json!({
            "oracle_id": "f9078d79-3250-44e8-aba1-ab52e0ba4425",
            "name": "Dread Wight",
            "layout": "normal",
            "mana_cost": "{3}{B}{B}",
            "type_line": "Creature — Zombie",
            "oracle_text": dread_wight_text,
            "power": "3",
            "toughness": "4",
        })
        .to_string(),
        ruleset,
    )
    .expect("Dread Wight compiles");
    let wight_trigger = dread_wight
        .abilities
        .iter()
        .find(|ability| ability.mechanic_id == "trigger.end_of_combat_paralyze_combat_objects")
        .expect("Dread Wight trigger");
    assert!(matches!(
        wight_trigger.spec.effects.as_slice(),
        [
            EffectSpec::ModifyRelatedObjects { counter: crate::CounterKind::Paralyzation, selector },
            EffectSpec::GiveAbility { recipient: EffectRecipient::Target, granted, .. },
        ] if selector.subject == EffectRecipient::Source
            && selector.relation == ObjectRelationKind::CombatOpponent
            && matches!(granted.as_ref(), AbilityAst::ActivatedEffects { effects, .. }
                if matches!(effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters{ optional: false,
                    counter: Some(crate::CounterKind::Paralyzation),
                    amount: crate::CounterChangeAmount::Fixed(-1),
                    recipient: EffectRecipient::Source,
                })]))
    ));
    assert!(matches!(
        crate::decode_created_replacement(&wight_trigger.program),
        Some(
            crate::CreatedReplacement::UntapDuringControllersUntapStepWhileCounter {
                target_capture: 0,
                counter_capture: 1,
            }
        )
    ));

    let frostbeast_text =
        "At end of combat, destroy all creatures blocking or blocked by this creature.";
    let frostbeast = compile_json_line(
        &serde_json::json!({
            "oracle_id": "39050823-ccda-43c0-818d-d5db15d82b99",
            "name": "Kjeldoran Frostbeast",
            "layout": "normal",
            "mana_cost": "{3}{G}{W}",
            "type_line": "Creature — Elemental Beast",
            "oracle_text": frostbeast_text,
            "power": "2",
            "toughness": "4",
        })
        .to_string(),
        ruleset,
    )
    .expect("Kjeldoran Frostbeast compiles");
    let frostbeast_trigger = frostbeast
        .abilities
        .iter()
        .find(|ability| {
            ability
                .mechanic_id
                .eq("trigger.end_of_combat_destroy_related_combat_objects")
        })
        .expect("Kjeldoran Frostbeast trigger");
    assert!(matches!(
        frostbeast_trigger.spec.effects.as_slice(),
        [EffectSpec::DestroyRelatedObjects { selector, regeneration_allowed: true }]
            if selector.subject == EffectRecipient::Source
                && selector.relation == ObjectRelationKind::CombatOpponent
    ));

    let sappers_text = "{R}{R}, {T}: Target creature you control can't be blocked this turn. Destroy it and this creature at end of combat.\n{R}{R}{R}{R}, {T}: Target creature you control can't be blocked this turn. Destroy it at end of combat.";
    let sappers = compile_json_line(
        &serde_json::json!({
            "oracle_id": "9e095761-cdae-4ab2-b2d3-099b0b39600a",
            "name": "Goblin Sappers",
            "layout": "normal",
            "mana_cost": "{1}{R}",
            "type_line": "Creature — Goblin",
            "oracle_text": sappers_text,
            "power": "1",
            "toughness": "1",
        })
        .to_string(),
        ruleset,
    )
    .expect("Goblin Sappers compiles");
    assert!(sappers.abilities.iter().any(|ability| matches!(
        &ability.ast,
        AbilityAst::ActivatedEffects { activation, effects, .. }
            if activation.taps_source
                && activation.mana_cost.as_ref().is_some_and(|cost| cost.symbols.len() == 2)
                && matches!(effects.as_slice(), [
                    EffectSpec::CantBeBlockedUntilEndOfTurn { recipient: crate::EffectRecipient::Target },
                    EffectSpec::ScheduleEffect {
                        unless_paid: None,
                        effect: crate::ScheduledPayload::CapturedObject {
                            subject: crate::EffectRecipient::Target,
                            action: crate::ScheduledObjectAction::Destroy { .. },
                        },
                        ..
                    },
                    EffectSpec::ScheduleEffect {
                        effect: crate::ScheduledPayload::CapturedObject {
                            subject: crate::EffectRecipient::Source,
                            action: crate::ScheduledObjectAction::Destroy { condition: None },
                        },
                        ..
                    },
                ])
    )));
    assert!(sappers.abilities.iter().any(|ability| matches!(
        &ability.ast,
        AbilityAst::ActivatedEffects { activation, effects, .. }
            if activation.taps_source
                && activation.mana_cost.as_ref().is_some_and(|cost| cost.symbols.len() == 4)
                && matches!(effects.as_slice(), [
                    EffectSpec::CantBeBlockedUntilEndOfTurn { recipient: crate::EffectRecipient::Target },
                    EffectSpec::ScheduleEffect {
                        unless_paid: None,
                        effect: crate::ScheduledPayload::CapturedObject {
                            subject: crate::EffectRecipient::Target,
                            action: crate::ScheduledObjectAction::Destroy { .. },
                        },
                        ..
                    },
                ])
    )));

    let cards = vec![dread_wight, frostbeast, sappers];
    let linked = crate::ruleset_for_cards(ruleset, &cards).expect("ICE combat ruleset");
    let catalog = crate::build_catalog(cards, &linked).expect("ICE combat catalog");
    for card in &catalog.cards {
        let expected = match card.oracle_id.as_str() {
            "f9078d79-3250-44e8-aba1-ab52e0ba4425" => dread_wight_text,
            "39050823-ccda-43c0-818d-d5db15d82b99" => frostbeast_text,
            "9e095761-cdae-4ab2-b2d3-099b0b39600a" => sappers_text,
            oracle_id => panic!("unexpected ICE combat card {oracle_id}"),
        };
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(card.id);
        assert!(
            report.is_complete(),
            "{}: {:?}",
            card.oracle_id,
            report.errors
        );
        assert_eq!(
            report.plain_text(&catalog).expect("ICE combat rules text"),
            expected,
            "{} rules text",
            card.oracle_id
        );
    }
}

/// Seraph's reanimation must arm a follow-up that sacrifices the card it moved.
///
/// Compiling alone would also accept a second printed ability that sacrifices
/// Seraph itself, so this pins the linked shape: the scheduled payload creates a
/// delayed ability, and that ability is the group's control-change follow-up.
fn assert_seraph_arms_control_loss_sacrifice(ruleset: &vizier_rules::Ruleset) {
    let source = r#"{"oracle_id":"a1c50bd1-120d-44ac-af20-13a90fc991e6","name":"Seraph","layout":"normal","mana_cost":"{6}{W}","type_line":"Creature — Angel","oracle_text":"Flying\nWhenever a creature dealt damage by this creature this turn dies, put that card onto the battlefield under your control at the beginning of the next end step. Sacrifice the creature when you lose control of this creature.","power":"4","toughness":"4","keywords":["Flying"]}"#;
    let compiled = compile_json_line(source, ruleset).expect("Seraph compiles");
    let payload = compiled
        .abilities
        .iter()
        .find(|ability| {
            ability
                .link
                .is_some_and(|link| link.role == crate::AbilityLinkRole::Pair)
        })
        .expect("scheduled reanimation payload");
    assert!(
        payload.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::CreateDelayedTriggeredAbility,
                ..
            }
        )),
        "the reanimation payload arms the control-loss follow-up"
    );
    let followup = compiled
        .abilities
        .iter()
        .find(|ability| {
            ability
                .link
                .is_some_and(|link| link.role == vizier_content_magic::DELAYED_FOLLOWUP_LINK_ROLE)
        })
        .expect("control-loss follow-up ability");
    assert_eq!(
        followup.link.expect("follow-up link").group,
        payload.link.expect("payload link").group,
        "the follow-up joins the payload's link group"
    );
    assert!(
        followup
            .spec
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.event == crate::TriggerEventKind::ControllerChanged),
        "the follow-up observes control changes"
    );
    assert_eq!(
        followup.spec.effects.as_slice(),
        [EffectSpec::LinkedObjectControlLossSacrifice],
        "the follow-up sacrifices the moved card rather than the source"
    );
}

/// Gaze of Pain changes the combatant's assignment without removing it.
///
/// Removing the attacker from combat would also stop that damage reaching the
/// defending player, so this pins the assignment rule instead.
fn assert_gaze_of_pain_shields_its_attacker(ruleset: &vizier_rules::Ruleset) {
    let source = r#"{"oracle_id":"b3a479d4-3e36-496b-abf8-b83231628d76","name":"Gaze of Pain","layout":"normal","mana_cost":"{1}{B}","type_line":"Sorcery","oracle_text":"Until end of turn, whenever a creature you control attacks and isn't blocked, you may choose to have it deal damage equal to its power to a target creature. If you do, it assigns no combat damage this turn."}"#;
    let compiled = compile_json_line(source, ruleset).expect("Gaze of Pain compiles");
    let armed = compiled
        .abilities
        .iter()
        .find(|ability| {
            ability
                .link
                .is_some_and(|link| link.role == crate::AbilityLinkRole::Pair)
        })
        .expect("delayed unblocked-attacker ability");
    let [target] = armed.spec.targets.as_slice() else {
        panic!("one required damage target");
    };
    assert_eq!(
        (target.minimum, target.maximum),
        (1, 1),
        "the damage target is required when the delayed ability triggers"
    );
    assert!(
        crate::compiler_ice_proofs::contains_action(
            &armed.program.operations,
            ActionKind::CreateRuleEffect,
        ),
        "the chosen attacker assigns no combat damage instead of leaving combat"
    );
    assert!(
        !crate::compiler_ice_proofs::contains_action(
            &armed.program.operations,
            ActionKind::ChangeCombatMembership,
        ),
        "the attacker stays in combat"
    );
}

fn contains_action(operations: &[Operation], expected: ActionKind) -> bool {
    operations.iter().any(|operation| match operation {
        Operation::ApplyAction { kind, .. } => *kind == expected,
        Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
            contains_action(operations, expected)
        }
        _ => false,
    })
}
