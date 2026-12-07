use super::*;
use crate::{GrantedKeyword, ManaColor, TargetSpecPredicate};
use vizier_rules::{ActionKind, Operation, RestrictionKind};

fn assert_beginning_combat_declined_payment_schedules_related_keyword() {
    let oracle = "At the beginning of each combat, unless you pay {R}, whenever this creature blocks or becomes blocked by a creature this combat, that creature gains first strike until end of turn.";
    let source = format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-000000001261","name":"Generic Combat Bargain","layout":"normal","mana_cost":"{{2}}{{R}}","type_line":"Creature — Goblin","oracle_text":"{oracle}","power":"2","toughness":"2"}}"#
    );
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled =
        crate::compile_oracle_fixture(&source, &ruleset).expect("generic combat bargain");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.event == crate::TriggerEventKind::StepOrPhase
                && trigger.step == Some(crate::TriggerStep::BeginningOfCombat)
                && trigger.controller_scope == TriggerControllerScope::Any
                && trigger.resolution_payment.as_ref().is_some_and(|payment|
                    payment.effect_on == crate::ResolutionPaymentOutcome::Declined)
                && matches!(effects.as_slice(), [EffectSpec::DelayedTrigger {
                    event: crate::TriggerEventKind::BecomesBlocking,
                    effect,
                }] if matches!(effect.as_ref(), EffectSpec::RelatedObjectsGainKeyword {
                    keyword: GrantedKeyword::FirstStrike,
                    selector,
                } if selector.subject == crate::EffectRecipient::Source
                    && selector.relation == crate::ObjectRelationKind::CombatOpponent
                    && selector.filters.is_empty()))
    ));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    crate::catalog_ability_shapes(&catalog).expect("artifact-valid delayed combat ability");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(
        report.errors.is_empty(),
        "render errors: {:#?}",
        report.errors
    );
    assert_eq!(report.plain_text(&catalog).expect("rendered text"), oracle);
}

fn assert_combat_subtype_pump_and_counter_state_trigger_compile_generically() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000001262","name":"Generic Tide Soldier","layout":"normal","mana_cost":"{1}{R}","type_line":"Creature — Dwarf Soldier","oracle_text":"Whenever this creature blocks or becomes blocked by one or more Zombies, this creature gets +1/+3 until end of turn.","power":"2","toughness":"1"}"#;
    let soldier =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
            .expect("generic subtype combat pump");
    assert!(matches!(
        &soldier.abilities[0].ast,
        AbilityAst::TriggeredEffects { trigger, effects, duration, .. }
            if trigger.event == crate::TriggerEventKind::BecomesBlocking
                && trigger.additional_events == [crate::TriggerEventKind::BecomesBlocked]
                && trigger.subject == TriggerSubject::Source
                && trigger.object_filter
                    == Some(TargetSpecPredicate::PermanentSubtype("Zombie".to_owned()))
                && *duration == Some(crate::EffectDuration::UntilEndOfTurn)
                && effects == &[EffectSpec::Pump {
                    power: crate::NumberExpr::Constant(1),
                    toughness: crate::NumberExpr::Constant(3),
                    recipient: crate::EffectRecipient::Source,
                }]
    ));

    let color_oracle = "Whenever this creature blocks or becomes blocked by one or more black creatures, this creature gets +2/+0 until end of turn.";
    let color_source = format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-000000001264","name":"Generic Color Guardian","layout":"normal","mana_cost":"{{4}}{{W}}","type_line":"Creature — Human Cleric","oracle_text":"{color_oracle}","power":"3","toughness":"3"}}"#
    );
    let color_card =
        crate::compile_oracle_fixture(&color_source, &crate::default_ruleset().expect("ruleset"))
            .expect("generic color combat pump");
    assert!(matches!(
        &color_card.abilities[0].ast,
        AbilityAst::TriggeredEffects { trigger, effects, duration, .. }
            if trigger.event == crate::TriggerEventKind::BecomesBlocking
                && trigger.additional_events == [crate::TriggerEventKind::BecomesBlocked]
                && trigger.subject == TriggerSubject::Source
                && trigger.object_filter == Some(TargetSpecPredicate::PermanentColor(ManaColor::Black))
                && *duration == Some(crate::EffectDuration::UntilEndOfTurn)
                && effects == &[EffectSpec::Pump {
                    power: crate::NumberExpr::Constant(2),
                    toughness: crate::NumberExpr::Constant(0),
                    recipient: crate::EffectRecipient::Source,
                }]
    ));
    let color_ruleset = crate::default_ruleset().expect("ruleset");
    let color_linked = crate::ruleset_for_cards(&color_ruleset, std::slice::from_ref(&color_card))
        .expect("linked color ruleset");
    let color_catalog =
        crate::build_catalog(vec![color_card], &color_linked).expect("color catalog");
    let rendered = crate::RulesTextRenderer::new(&color_catalog, crate::ReminderPolicy::None)
        .render_card(color_catalog.cards[0].id);
    assert!(
        rendered.errors.is_empty(),
        "render errors: {:#?}",
        rendered.errors
    );
    assert_eq!(
        rendered
            .plain_text(&color_catalog)
            .expect("rendered color text"),
        color_oracle
    );

    let tide = r#"{"oracle_id":"00000000-0000-4000-8000-000000001263","name":"Generic Tide Field","layout":"normal","mana_cost":"{2}{U}","type_line":"Enchantment","oracle_text":"As long as there are exactly three charge counters on this enchantment, all blue creatures get +2/+0.\nWhenever there are four or more charge counters on this enchantment, remove all charge counters from it."}"#;
    let tide = crate::compile_oracle_fixture(tide, &crate::default_ruleset().expect("ruleset"))
        .expect("generic exact and threshold counter abilities");
    assert!(matches!(
        &tide.abilities[0].ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::Conditional {
                condition: crate::EffectCondition::SourceCounterCountExact {
                    counter: crate::CounterKind::Charge,
                    count: 3,
                },
                effect,
                otherwise: None,
            }] if matches!(effect.as_ref(), EffectSpec::StaticPowerToughness {
                power: 2,
                toughness: 0,
                selector,
                ..
            } if selector.color == Some(ManaColor::Blue)))
    ));
    assert!(matches!(
        &tide.abilities[1].ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.event == crate::TriggerEventKind::StateTrigger
                && matches!(effects.as_slice(), [EffectSpec::ChangeSourceCounters {
                    counter: crate::CounterKind::Charge,
                    amount: crate::ResolutionNumberExpression::SourceCounterCount {
                        counter: crate::CounterKind::Charge,
                    },
                    maximum: None,
                }])
    ));
    let cards = vec![soldier, tide];
    let ruleset = crate::default_ruleset().expect("ruleset");
    let linked = crate::ruleset_for_cards(&ruleset, &cards).expect("linked ruleset");
    let catalog = crate::build_catalog(cards, &linked).expect("catalog");
    crate::catalog_ability_shapes(&catalog).expect("artifact-valid combat and counter abilities");
}

#[test]
fn spell_cast_and_source_death_triggers_compose_typed_clause_parts() {
    super::attached_land_death_return::assert_contract();
    super::attached_combat_mana::assert_support();
    super::attached_combat_life::assert_support();
    super::attached_damage_history::assert_support();
    crate::compiler_count_scaled::assert_attached_support();
    crate::compiler_static_damage::assert_attached_support();
    super::entry_destroy::tests::entry_destroy_preserves_target_and_source_axes();
    super::entry_destroy::tests::entry_destroy_compiles_and_renders_without_identity();
    super::entry_spell_return::tests::assert_entry_spell_return_contract();
    super::entry_search::tests::entry_search_compiles_renders_and_roundtrips_without_identity();
    super::source_combat_pump::tests::assert_attack_pump_shape_contract();
    crate::compiler_opus::tests::payment_effects_compile_and_roundtrip();
    crate::compiler_opus::tests::label_and_metadata_do_not_invent_a_rule();
    crate::compiler_opus::tests::rendering_refuses_changed_payment_and_trigger_contracts();
    crate::compiler_monarch::tests::source_entry_monarch_compiles_and_renders();
    super::attacked_controller::tests::attacked_controller_compiles_and_roundtrips();
    crate::compiler_firebending::tests::assert_firebending_contract();
    super::flurry::tests::assert_flurry_contract();
    super::magecraft::tests::assert_magecraft_contract();
    super::spell_cast_pump::tests::assert_spell_cast_pump_contract();
    super::enters_pump_target::tests::assert_enters_pump_target_contract();
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000180","name":"Generic Forge Keeper","layout":"normal","mana_cost":"{3}","type_line":"Artifact Creature — Construct","oracle_text":"Whenever an opponent casts an artifact spell, put a +1/+1 counter on this creature.\nWhenever a player casts an artifact spell, you may pay {1}. If you do, you gain 1 life.\nWhen this creature dies, add {C}{C}{C}{C}.","power":"2","toughness":"2"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
            .expect("generic spell-cast and death triggers");

    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.event == crate::TriggerEventKind::SpellCast
                && trigger.controller_scope
                    == TriggerControllerScope::OpponentOfSourceController
                && matches!(
                    trigger.object_filter.as_ref(),
                    Some(TargetSpecPredicate::SpellType(PermanentType::Artifact))
                )
                && effects == &[EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters{ optional: false,
                    counter: Some(crate::CounterKind::PlusOnePlusOne),
                    amount: crate::CounterChangeAmount::Fixed(1),
                    recipient: crate::EffectRecipient::Source,
                })]
    ));
    assert!(matches!(
        &compiled.abilities[1].ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.event == crate::TriggerEventKind::SpellCast
                && trigger.controller_scope == TriggerControllerScope::Any
                && trigger.resolution_payment.as_ref().is_some_and(|payment| matches!(
                    &payment.cost,
                    ResolutionPaymentCostSpec::Fixed(cost) if cost.symbols.len() == 1
                ))
                && effects == &[EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::GainLife {
                        player: TriggerPlayer::AbilityController,
                        amount: 1,
                    },
                }]
    ));
    assert!(matches!(
        &compiled.abilities[2].ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.event == crate::TriggerEventKind::ZoneChange
                && trigger.subject == TriggerSubject::Source
                && effects == &[EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::AddMana {
                        player: TriggerPlayer::AbilityController,
                        color: crate::ManaColor::Colorless,
                        amount: 4,
                    },
                }]
    ));

    let soul_barrier = r#"{"oracle_id":"00000000-0000-4000-8000-000000000181","name":"Generic Soul Barrier","layout":"normal","mana_cost":"{2}{U}","type_line":"Enchantment","oracle_text":"Whenever an opponent casts a creature spell, this enchantment deals 2 damage to that player unless they pay {2}."}"#;
    let soul_barrier =
        crate::compile_oracle_fixture(soul_barrier, &crate::default_ruleset().expect("ruleset"))
            .expect("generic Soul Barrier trigger");
    assert!(matches!(
        &soul_barrier.abilities[0].ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.event == crate::TriggerEventKind::SpellCast
                && trigger.controller_scope
                    == TriggerControllerScope::OpponentOfSourceController
                && trigger.object_filter
                    == Some(TargetSpecPredicate::SpellType(PermanentType::Creature))
                && trigger.resolution_payment.is_some()
                && effects == &[EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::DealDamage {
                        player: TriggerPlayer::SubjectController,
                        amount: 2,
                    },
                }]
    ));
    assert_drk_trigger_cards_compile_from_event_and_damage_clauses();
    assert_beginning_combat_declined_payment_schedules_related_keyword();
    assert_combat_subtype_pump_and_counter_state_trigger_compile_generically();
}

fn assert_drk_trigger_cards_compile_from_event_and_damage_clauses() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let shark = crate::compile_oracle_fixture(
        r#"{"oracle_id":"44a10a63-be9c-4f1d-aad6-b5337112bda5","name":"Giant Shark","layout":"normal","mana_cost":"{5}{U}","type_line":"Creature — Shark","oracle_text":"This creature can't attack unless defending player controls an Island.\nWhenever this creature blocks or becomes blocked by a creature that has been dealt damage this turn, this creature gets +2/+0 and gains trample until end of turn.\nWhen you control no Islands, sacrifice this creature.","power":"4","toughness":"4"}"#,
        &ruleset,
    )
    .expect("Giant Shark");
    assert!(matches!(
        &shark.abilities[1].ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.event == crate::TriggerEventKind::CombatBlock
                && trigger.object_filter == Some(TargetSpecPredicate::CreatureDealtDamageThisTurn)
                && matches!(effects.as_slice(), [
                    EffectSpec::Pump { power: crate::NumberExpr::Constant(2), toughness: crate::NumberExpr::Constant(0), .. },
                    EffectSpec::GrantKeyword { keyword: GrantedKeyword::Trample, .. },
                ])
    ));

    let shrine = crate::compile_oracle_fixture(
        r#"{"oracle_id":"5e35df8a-2404-4b3b-888a-25d663bd4383","name":"Goblin Shrine","layout":"normal","mana_cost":"{1}{R}{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nAs long as enchanted land is a basic Mountain, Goblin creatures get +1/+0.\nWhen this Aura leaves the battlefield, it deals 1 damage to each Goblin creature."}"#,
        &ruleset,
    )
    .expect("Goblin Shrine trigger");
    assert!(matches!(
        &shrine.abilities[2].ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.event == crate::TriggerEventKind::ZoneChange
                && trigger.subject == crate::TriggerSubject::Source
                && trigger.object_filter.is_none()
                && matches!(effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::MassDamage {opponents_only: false,
                    exclude_source: false,
                    amount: crate::NumberExpr::Constant(1),
                    required_subtypes,
                    excluded_subtypes,
                    permanent_types,
                    players: false,
                    attacking: false,
                    keyword: None,
                })] if required_subtypes == &["Goblin"]
                    && excluded_subtypes.is_empty()
                    && permanent_types == &[PermanentType::Creature])
    ));
    assert_source_leaves_subtype_damage_parses_without_card_identity_dispatch(&ruleset);
}

fn assert_source_leaves_subtype_damage_parses_without_card_identity_dispatch(
    ruleset: &vizier_rules::Ruleset,
) {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000182","name":"Generic Merfolk Shrine","layout":"normal","mana_cost":"{1}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nWhen this Aura leaves the battlefield, it deals 2 damage to each Merfolk creature."}"#;
    let compiled = crate::compile_oracle_fixture(source, ruleset).expect("generic Aura departure");
    assert!(matches!(
        &compiled.abilities[1].ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::MassDamage {
                amount: crate::NumberExpr::Constant(2),
                required_subtypes,
                permanent_types,
                ..
            })] if required_subtypes == &["Merfolk"]
                && permanent_types == &[PermanentType::Creature])
    ));
}

#[test]
fn opponent_chosen_land_upkeep_compiles_without_card_identity_dispatch() {
    super::upkeep_sacrifice_any_creature::assert_contract();
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000178","name":"Generic Demonic Host","layout":"normal","mana_cost":"{3}{B}{B}{B}","type_line":"Creature — Demon","oracle_text":"{T}: Destroy target land.\nAt the beginning of your upkeep, unless you pay {B}{B}{B}, tap this creature and sacrifice a land of an opponent's choice.","power":"5","toughness":"5"}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("upkeep trigger");
    assert_eq!(compiled.abilities.len(), 2);
    let trigger = compiled.abilities[1]
        .spec
        .trigger
        .as_ref()
        .expect("upkeep trigger");
    assert!(trigger.resolution_payment.is_some());
    let sacrifice = trigger
        .resolution_sacrifice
        .as_ref()
        .expect("land sacrifice");
    assert_eq!(
        sacrifice.chooser,
        crate::ResolutionSacrificeChooser::OpponentChosenByAbilityController
    );
    assert_eq!(
        sacrifice.effect_on,
        crate::ResolutionSacrificeOutcome::Always
    );
    let death_source = r#"{"oracle_id":"00000000-0000-4000-8000-000000001101","name":"Generic Earthlink","layout":"normal","mana_cost":"{2}{G}","type_line":"Enchantment","oracle_text":"Whenever a creature dies, that creature's controller sacrifices a land of their choice."}"#;
    let death_compiled =
        crate::compile_oracle_fixture(death_source, &ruleset).expect("death sacrifice trigger");
    let AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = &death_compiled.abilities[0].ast
    else {
        panic!("triggered ability");
    };
    let sacrifice = trigger
        .resolution_sacrifice
        .as_ref()
        .expect("land sacrifice choice");
    assert_eq!(trigger.subject, TriggerSubject::Any);
    assert_eq!(trigger.controller_scope, TriggerControllerScope::Any);
    assert_eq!(
        trigger.object_filter,
        Some(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Creature,
        ]))
    );
    assert_eq!(sacrifice.controller, TriggerPlayer::SubjectController);
    assert_eq!(
        sacrifice.predicate,
        TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land,])
    );
    assert_eq!(sacrifice.minimum, 1);
    assert!(effects.is_empty());

    let entry_source = r#"{"oracle_id":"00000000-0000-4000-8000-000000001102","name":"Generic Kjeldoran Dead","layout":"normal","mana_cost":"{B}","type_line":"Creature — Skeleton","oracle_text":"When this creature enters, sacrifice a creature.\n{B}: Regenerate this creature.","power":"3","toughness":"1"}"#;
    let entry_compiled =
        crate::compile_oracle_fixture(entry_source, &ruleset).expect("entry sacrifice trigger");
    let AbilityAst::TriggeredEffects { trigger, .. } = &entry_compiled.abilities[0].ast else {
        panic!("triggered ability");
    };
    let sacrifice = trigger
        .resolution_sacrifice
        .as_ref()
        .expect("creature sacrifice choice");
    assert_eq!(trigger.subject, TriggerSubject::Source);
    assert!(!sacrifice.exclude_source);
    assert_eq!(sacrifice.controller, TriggerPlayer::AbilityController);
    assert_eq!(
        sacrifice.predicate,
        TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature,])
    );
    assert_eq!(sacrifice.minimum, 1);
}

#[test]
fn land_play_permission_and_trigger_compile_without_card_identity_dispatch() {
    super::entry_other_damage::tests::fixed_entry_other_damage_preserves_amount_selection_and_roundtrip();
    super::entry_other_damage::tests::energy_payment_lowers_gain_cost_and_bound_reflexive_without_card_identity();
    crate::compiler_land_entry_return::assert_entry_return_contract();
    super::entry_energy::tests::energy_entry_compiles_renders_and_roundtrips_without_identity_dispatch();
    super::entry_energy::tests::energy_cast_tail_compiles_as_one_conditioned_continuation_after_unconditional_gain();
    crate::compiler_triggers::enter_draw::tests::assert_enters_draw_contract();
    super::entry_investigate::tests::assert_entry_investigate_contract();
    crate::compiler_explore::tests::generic_entering_creature_explore_compiles();
    crate::compiler_triggers::entry_tapped::tests::controlled_tapped_entry_trigger_compiles_and_renders();
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000175","name":"Generic Land Bond","layout":"normal","mana_cost":"{G}","type_line":"Enchantment","oracle_text":"You may play any number of lands on each of your turns.\nWhenever you play a land, if it wasn't the first land you played this turn, this enchantment deals 1 damage to you."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
            .expect("land-play permission and trigger");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::StaticEffects { effects, .. }
            if effects == &[EffectSpec::StaticUnlimitedLandPlays]
    ));
    assert!(matches!(
        &compiled.abilities[1].ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.event == crate::TriggerEventKind::LandPlayed
                && matches!(effects.as_slice(), [EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::DealDamage {
                        player: TriggerPlayer::AbilityController,
                        amount: 1,
                    },
                }])
    ));
}

#[test]
fn life_rule_clauses_compile_without_card_identity_dispatch() {
    super::life_gain_counter::tests::life_gain_counter_compiles_and_renders();
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000176","name":"Generic Life Covenant","layout":"normal","mana_cost":"{B}{B}{B}{B}","type_line":"Enchantment","oracle_text":"As this enchantment enters, you lose life equal to your life total.\nYou don't lose the game for having 0 or less life.\nIf you would gain life, draw that many cards instead.\nWhenever you're dealt damage, sacrifice that many nontoken permanents. If you can't, you lose the game.\nWhen this enchantment is put into a graveyard from the battlefield, you lose the game.","keywords":[]}"#;
    let compiled = crate::compiler::compile_oracle_fixture(
        source,
        &crate::default_ruleset().expect("ruleset"),
    )
    .expect("life rules");
    assert_eq!(compiled.abilities.len(), 5);
    let native_ids = compiled
        .abilities
        .iter()
        .flat_map(|ability| &ability.program.operations)
        .filter_map(|operation| match operation {
            Operation::NativeCall { operation_id, .. } => Some(*operation_id),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(native_ids.is_empty());
    let action_kinds = compiled
        .abilities
        .iter()
        .flat_map(|ability| &ability.program.operations)
        .filter_map(|operation| match operation {
            Operation::ApplyAction { kind, .. } => Some(*kind),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        action_kinds,
        vec![
            ActionKind::ObjectSelection,
            ActionKind::BatchSacrifice,
            ActionKind::LoseGame
        ]
    );
    let restriction_kinds = compiled
        .abilities
        .iter()
        .flat_map(|ability| &ability.program.operations)
        .filter_map(|operation| match operation {
            Operation::EmitRestriction { kind, .. } => Some(*kind),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        restriction_kinds,
        vec![
            RestrictionKind::CantLoseForLifeTotal,
            RestrictionKind::ReplaceLifeGainWithDraw,
        ]
    );
}

fn compile_trigger_fixture(clause: &str, aura: bool) -> crate::CompiledAbility {
    let oracle_text = if aura {
        format!("Enchant creature\n{clause}")
    } else {
        clause.to_owned()
    };
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000001262",
        "name": "Generic Trigger Subject", "layout": "normal",
        "type_line": if aura { "Enchantment — Aura" } else { "Creature" },
        "power": if aura { None } else { Some("2") },
        "toughness": if aura { None } else { Some("3") },
        "oracle_text": oracle_text,
    })
    .to_string();
    let card = crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap())
        .unwrap_or_else(|error| panic!("{clause}: {error:?}"));
    card.abilities
        .into_iter()
        .find(|ability| ability.spec.trigger.is_some())
        .expect("typed trigger")
}

#[test]
fn parses_basilisk_combat_trigger_without_card_identity() {
    super::combat_relation_nonblack::tests::nonblack_delayed_destroy_compiles_and_renders();
    super::combat_relation::assert_blue_black_combat_pump_contract();
    for (clause, subject, filter) in [
        (
            "Whenever this creature blocks or becomes blocked by a non-Wall creature, destroy that creature at end of combat.",
            TriggerSubject::Any,
            TargetSpecPredicate::PermanentWithoutSubtype("Wall".to_owned()),
        ),
        (
            "Whenever this creature blocks a creature, destroy that creature at end of combat.",
            TriggerSubject::CombatBlocker,
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
        ),
        (
            "Whenever this creature blocks or becomes blocked by a green or white creature, destroy that creature at end of combat.",
            TriggerSubject::Any,
            TargetSpecPredicate::PermanentColors(vec![ManaColor::Green, ManaColor::White]),
        ),
        (
            "Whenever this creature blocks or becomes blocked by a green creature, destroy that creature at end of combat.",
            TriggerSubject::Any,
            TargetSpecPredicate::PermanentColor(ManaColor::Green),
        ),
        (
            "Whenever enchanted creature blocks or becomes blocked by a non-Wall creature, destroy the other creature at end of combat.",
            TriggerSubject::AttachedObject,
            TargetSpecPredicate::PermanentWithoutSubtype("Wall".to_owned()),
        ),
    ] {
        let ability = compile_trigger_fixture(clause, clause.contains("enchanted creature"));
        let trigger = ability
            .spec
            .trigger
            .as_ref()
            .expect("combat relation trigger");
        assert_eq!(trigger.object_filter, Some(filter));
        assert_eq!(trigger.subject, subject);
        assert_eq!(ability.spec.effects, [EffectSpec::CreateDelayedDestroy]);
    }
}

#[test]
fn parses_attacker_only_required_subtype_combat_trigger() {
    let ability = compile_trigger_fixture(
        "Whenever this creature becomes blocked by a Wall, destroy that Wall at end of combat.",
        false,
    );
    let trigger = ability
        .spec
        .trigger
        .as_ref()
        .expect("attacker blocked trigger");
    assert_eq!(trigger.subject, TriggerSubject::CombatAttacker);
    assert_eq!(
        trigger.object_filter,
        Some(TargetSpecPredicate::PermanentSubtype("Wall".to_owned()))
    );
    assert_eq!(ability.spec.effects, [EffectSpec::CreateDelayedDestroy]);
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-0000000005f1","name":"Generic Cohort","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Creature — Zombie","oracle_text":"Whenever this creature blocks or becomes blocked by a creature, that creature can't be regenerated this turn.","power":"2","toughness":"3"}"#;
    let card = crate::compile_oracle_fixture(source, &ruleset).expect("combat prohibition");
    let ability = &card.abilities[0];
    let trigger = ability.spec.trigger.as_ref().expect("combat trigger");
    assert_eq!(trigger.event, crate::TriggerEventKind::CombatBlock);
    assert_eq!(trigger.subject, crate::TriggerSubject::Any);
    assert_eq!(
        trigger.object_filter,
        Some(crate::TargetSpecPredicate::PermanentTypes(vec![
            crate::PermanentType::Creature,
        ]))
    );
    assert_eq!(
        ability.spec.effects,
        vec![crate::EffectSpec::CantBeRegeneratedUntilEndOfTurn]
    );
    assert!(matches!(
        ability.program.parameters.as_slice(),
        [subject, ability_parameter]
            if subject.value_type == vizier_rules::ValueType::Object
                && ability_parameter.value_type == vizier_rules::ValueType::Ability
    ));
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::AsTarget { input, .. }
            if input.value_type == vizier_rules::ValueType::Object
    )));
    assert!(matches!(
        ability.continuous_programs.as_slice(),
        [program] if matches!(
            crate::decode_static_operation(program),
            Ok(crate::StaticOperation::CantBeRegenerated { target_capture: 0 })
        )
    ));
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(
        !catalog
            .face(catalog.cards[0].default_face)
            .expect("face")
            .abilities
            .is_empty()
    );
    assert!(
        report.errors.is_empty(),
        "rendering errors: {:#?}",
        report.errors
    );
    assert_eq!(
        report.plain_text(&catalog).expect("rendered rules text"),
        "Whenever this creature blocks or becomes blocked by a creature, that creature can't be regenerated this turn."
    );
}

#[test]
fn parses_attached_death_trigger_without_card_identity() {
    super::attached_permanent_entry_untap::assert_contract();
    super::attached_damage_control::tests::attached_damage_control_compiles_and_renders();
    super::attached_end_step_damage::tests::attached_creature_end_step_damage_compiles_and_renders(
    );
    super::attached_tap_damage::tests::attached_creature_tap_damage_targets_its_controller_and_renders();
    let ability = compile_trigger_fixture(
        "When enchanted creature dies, this Aura deals damage equal to that creature's toughness to the creature's controller.",
        true,
    );
    assert_eq!(
        ability
            .spec
            .trigger
            .as_ref()
            .expect("death trigger")
            .subject,
        TriggerSubject::AttachedObject
    );
    assert_eq!(
        ability.spec.effects,
        [EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::DamageSubjectControllerEqualToToughness,
        }]
    );
    assert_drk_source_combat_pumps_compile();
    assert_attached_combat_and_return_triggers();
}

fn assert_drk_source_combat_pumps_compile() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let murk = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00358a89-2058-448b-a2fd-389f639ba2da","name":"Murk Dwellers","layout":"normal","mana_cost":"{3}{B}","type_line":"Creature — Zombie","oracle_text":"Whenever this creature attacks and isn't blocked, it gets +2/+0 until end of combat.","power":"2","toughness":"2"}"#,
        &ruleset,
    )
    .expect("unblocked source pump");
    assert!(matches!(
        &murk.abilities[0].ast,
        AbilityAst::TriggeredEffects {
            trigger,
            effects,
            duration: Some(crate::EffectDuration::UntilEndOfCombat),
            ..
        } if trigger.event == crate::TriggerEventKind::AttackerUnblocked
            && matches!(effects.as_slice(), [EffectSpec::Pump {
                power: crate::NumberExpr::Constant(2),
                toughness: crate::NumberExpr::Constant(0),
                recipient: crate::EffectRecipient::Source,
            }])
    ));
    let cave_people = crate::compile_oracle_fixture(
        r#"{"oracle_id":"6a4e8d44-e6ee-40f7-8df4-52fa4cb346aa","name":"Cave People","layout":"normal","mana_cost":"{1}{R}{R}","type_line":"Creature — Human","oracle_text":"Whenever this creature attacks, it gets +1/-2 until end of turn.\n{1}{R}{R}, {T}: Target creature gains mountainwalk until end of turn. (It can't be blocked as long as defending player controls a Mountain.)","power":"1","toughness":"4"}"#,
        &ruleset,
    )
    .expect("source attack pump");
    assert!(matches!(
        &cave_people.abilities[0].ast,
        AbilityAst::TriggeredEffects {
            trigger,
            effects,
            duration: Some(crate::EffectDuration::UntilEndOfTurn),
            ..
        } if trigger.event == crate::TriggerEventKind::AttackersDeclared
            && matches!(effects.as_slice(), [EffectSpec::Pump {
                power: crate::NumberExpr::Constant(1),
                toughness: crate::NumberExpr::Constant(-2),
                recipient: crate::EffectRecipient::Source,
            }])
    ));
}

fn assert_attached_combat_and_return_triggers() {
    let cloak = compile_trigger_fixture(
        "Whenever enchanted creature attacks and isn't blocked, you may have it assign no combat damage this turn. If you do, defending player discards a card at random.",
        true,
    );
    assert!(matches!(
        &cloak.ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.event == crate::TriggerEventKind::AttackerUnblocked
                && trigger.controller_scope == TriggerControllerScope::SourceController
                && trigger.subject == TriggerSubject::AttachedObject
                && matches!(effects.as_slice(), [
                    EffectSpec::CreateRuleEffect {
                        rule: vizier_rules::CapturedRuleKind::AssignsNoCombatDamage,
                        recipient: crate::EffectRecipient::TriggerEventObject,
                        duration: crate::EffectDuration::UntilEndOfTurn,
                    },
                    EffectSpec::RandomDiscard { count: crate::NumberExpr::Constant(1), recipient: crate::EffectRecipient::TriggerEventPlayer },
                ])
    ));

    let aggression = compile_trigger_fixture(
        "At the beginning of the end step of enchanted creature's controller, destroy that creature if it didn't attack this turn.",
        true,
    );
    assert!(matches!(
        &aggression.ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.step == Some(TriggerStep::End)
                && trigger.controller_scope == TriggerControllerScope::AttachedController
                && trigger.subject == TriggerSubject::AttachedObject
                && trigger.intervening_condition.is_none()
                && matches!(effects.as_slice(), [EffectSpec::Conditional {
                    condition: crate::EffectCondition::ObjectDidNotAttackThisTurn,
                    effect,
                    otherwise: None,
                }] if **effect == EffectSpec::DestroyObject {
                    recipient: crate::EffectRecipient::AttachedObject,
                    regeneration_allowed: true,
                })
    ));
}

#[test]
fn parses_damaged_creature_death_trigger_without_card_identity() {
    let parsed = compile_trigger_fixture(
        "Whenever a creature dealt damage by this creature this turn dies, put a +1/+1 counter on this creature.",
        false,
    );
    assert!(matches!(
        &parsed.ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. } if trigger.subject == TriggerSubject::DamagedBySourceThisTurn
            && matches!(effects.as_slice(), [EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::PutPlusOneCounterOnSource,
            }])
    ));

    let return_trigger = compile_trigger_fixture(
        "At the beginning of each end step, if a creature dealt damage by this creature this turn died, put that card onto the battlefield under your control. Sacrifice it when you lose control of this creature.",
        false,
    );
    assert!(matches!(
        &return_trigger.ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. } if trigger.event == crate::TriggerEventKind::StepOrPhase
            && trigger.step == Some(TriggerStep::End)
            && trigger.controller_scope == TriggerControllerScope::Any
            && trigger.subject == TriggerSubject::Any
            && matches!(effects.as_slice(), [EffectSpec::ObjectSetZoneChange {
                selection: crate::ObjectSetZoneChangeSelection::DamageDeathArrivalsThisTurn {
                    damage_source: EffectRecipient::Source,
                    permanent_type: PermanentType::Creature,
                },
                destination: crate::ZoneMoveDestination::SourceControllerBattlefield,
                followup: crate::ObjectSetZoneChangeFollowup::SacrificeArrivalsOnControlLoss {
                    subject: EffectRecipient::Source,
                },
                ..
            }])
    ));
}

#[test]
fn parses_damage_to_source_trigger_without_card_identity() {
    attached_event_destroy::tests::attached_creature_tap_or_damage_destroys_only_that_creature();
    attached_event_destroy::tests::cryoshatter_oracle_text_compiles_without_identity_dispatch();
    attached_event_destroy::tests::attachment_rendering_refuses_unrendered_trigger_axes();
    attached_tap_damage_reattach::tests::attached_land_tap_destroys_damages_and_requires_a_new_land_choice();
    attached_tap_damage_reattach::tests::steam_vines_oracle_text_compiles_without_identity_dispatch(
    );
    counter_events::tests::upkeep_and_attached_land_tap_remove_separate_source_counters();
    last_counter_removed::tests::last_named_counter_removal_destroys_attached_land_and_damages_its_controller();
    last_counter_removed::tests::orcish_mine_oracle_text_compiles_without_identity_dispatch();
}

/// Rule 702.23a and 702.23b: the rampage resolution reads the blockers where
/// it resolves and multiplies the step by the ones beyond the first, so the
/// bonus is not the step alone.
#[test]
fn rampage_resolution_scales_the_step_by_the_blockers_beyond_the_first() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-0000000009a1","name":"Generic Rampaging Giant","layout":"normal","mana_cost":"{3}{R}{R}{R}","type_line":"Creature — Giant","power":"4","toughness":"4","keywords":["Rampage"],"oracle_text":"Rampage 2 (Whenever this creature becomes blocked, it gets +2/+2 until end of turn for each creature blocking it beyond the first.)"}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("rampage creature");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let granted = catalog
        .abilities
        .iter()
        .find(|ability| ability.traits.contains(&crate::AbilityTrait::Rampage))
        .expect("granted rampage ability");
    let program = granted
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .expect("rampage resolution program");
    let blocker_counts = program
        .operations
        .iter()
        .filter(|operation| {
            matches!(
                operation,
                Operation::Query {
                    kind: vizier_rules::QueryKind::ObjectSetSize,
                    ..
                }
            )
        })
        .count();
    assert_eq!(blocker_counts, 1);
    assert!(
        program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::CheckedMultiply { .. }))
    );
    assert!(
        program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::CheckedSubtractFloorZero { .. }))
    );
    assert_eq!(
        crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("rendered rules text"),
        "Rampage 2 (Whenever this creature becomes blocked, it gets +2/+2 until end of turn for each creature blocking it beyond the first.)"
    );
    assert_colored_source_damage_trigger_compiles_to_captured_damage();
    assert_total_war_compiles_to_an_active_player_untapped_destroy_set();
    crate::compiler_triggers::entry_damage_land_tests::land_entry_damage_round_trips_with_tapped_and_mana_clauses();
    crate::compiler_triggers::entry_damage::tests::entry_damage_compiles_and_renders_from_typed_ability();
    crate::compiler_fixed_opponent_damage_tests::assert_fixed_opponent_damage_triggers_compile_and_render();
}

fn assert_colored_source_damage_trigger_compiles_to_captured_damage() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-0000-0000-00000000011e","name":"Any Red Damage Ward","layout":"normal","mana_cost":"{2}{W}{W}","type_line":"Enchantment","oracle_text":"Whenever a red creature or spell deals damage, this enchantment deals that much damage to that creature's or spell's controller."}"#,
        &ruleset,
    )
    .expect("colored source damage trigger");
    let AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = &compiled.abilities[0].ast
    else {
        panic!("expected colored source damage trigger");
    };
    assert_eq!(trigger.subject, TriggerSubject::Any);
    assert_eq!(
        trigger.object_filter,
        Some(TargetSpecPredicate::SpellOrCreatureColor(ManaColor::Red))
    );
    // The damage returns to the damaging object's controller, not to the
    // enchantment's controller.
    assert_eq!(
        effects,
        &[EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::DealDamageEqualToCapturedDamage {
                player: TriggerPlayer::SubjectController,
            },
        }]
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::Damage,
                        ..
                    }
                )
            })
    );
}

fn assert_total_war_compiles_to_an_active_player_untapped_destroy_set() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-0000-0000-00000000011f","name":"Generic Total War","layout":"normal","mana_cost":"{2}{R}{R}","type_line":"Enchantment","oracle_text":"Whenever a player attacks with one or more creatures, destroy all untapped non-Wall creatures that player controls that didn't attack, except for creatures the player hasn't controlled continuously since the beginning of the turn."}"#,
        &ruleset,
    )
    .expect("total war trigger");
    let AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = &compiled.abilities[0].ast
    else {
        panic!("expected total war trigger");
    };
    assert_eq!(trigger.event, crate::TriggerEventKind::AttackersDeclared);
    assert_eq!(trigger.controller_scope, TriggerControllerScope::Any);
    assert_eq!(trigger.subject, TriggerSubject::Any);
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::DestroyObjectSet {
            method: crate::ObjectSetDestruction::Immediate,
            selector: crate::ObjectSetSelector {
                permanent_types,
                controller: Some(crate::EffectRecipient::ActivePlayer),
                excluded_subtypes,
                tapped: Some(false),
                ..
            },
            conditions,
            regeneration_allowed: true,
        }] if permanent_types == &[PermanentType::Creature]
            && excluded_subtypes == &["Wall"]
            && conditions == &[
                crate::EffectCondition::ObjectContinuouslyControlledBySinceTurnStart {
                    player: crate::EffectRecipient::ActivePlayer,
                },
                crate::EffectCondition::ObjectDidNotAttackThisTurn,
            ]
    ));
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::Select {
                        selector: vizier_rules::SelectorKind::ObjectsInSetUntapped,
                        ..
                    }
                )
            })
    );
}

#[test]
fn entry_target_counter_compiles_and_roundtrips_exact_counter_and_target() {
    super::entry_tap_remove_all_counters::tests::attached_entry_strips_all_counters_after_tapping();
    entry_mill::tests::entry_mill_lowers_and_renders_without_card_identity();
    entry_mill::tests::entry_mill_recovery_lowers_in_order_and_rejects_mutated_operands();
    super::entry_target_counter::tests::assert_entry_target_counter_contract();
}
