//! Typed trigger forms shared by counter-bearing and combat Auras.

use crate::ability_spec::{one, step_trigger_spec, trigger_ast, trigger_ast_with_targets};
use crate::{
    AbilityAst, AbilityZone, EffectRecipient, EffectSpec, LibrarySearchPlan, PermanentType,
    SourceTapCondition, TargetSpecPredicate, TriggerControllerScope, TriggerEffect,
    TriggerEventKind, TriggerPlayer, TriggerSpec, TriggerStep, TriggerSubject,
    ZoneChangeReasonFilter, ZoneMoveDestination,
};

pub(crate) fn upkeep_counter_damage(
    counter: crate::CounterKind,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::AttachedController,
        SourceTapCondition::Any,
    );
    trigger.subject = TriggerSubject::AttachedObject;
    (
        trigger_ast(
            trigger,
            vec![EffectSpec::SourceCounterDamage {
                counter,
                recipient: EffectRecipient::ActivePlayer,
            }],
        ),
        "trigger.attached_controller_upkeep_source_counter_damage",
        "trigger.attached_controller_upkeep_source_counter_damage",
    )
}

pub(crate) fn attached_death_counter_damage(
    counter: crate::CounterKind,
    target: TargetSpecPredicate,
) -> (AbilityAst, &'static str, &'static str) {
    (
        trigger_ast_with_targets(
            attached_creature_death_trigger(),
            vec![one(target)],
            vec![EffectSpec::SourceCounterDamage {
                counter,
                recipient: EffectRecipient::Target,
            }],
        ),
        "trigger.attached_creature_dies_source_counter_damage_target",
        "trigger.attached_death_source_counter_damage_target",
    )
}

pub(crate) fn attached_death_damage_to_controller(
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        trigger_ast(
            attached_creature_death_trigger(),
            vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player: TriggerPlayer::SubjectController,
                    amount,
                },
            }],
        ),
        "trigger.attached_creature_dies_source_damage_controller",
        "trigger.attached_death_source_damage_controller",
    )
}

fn attached_creature_death_trigger() -> TriggerSpec {
    TriggerSpec {
        event: TriggerEventKind::ZoneChange,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: Some(AbilityZone::Battlefield),
        to_zone: Some(AbilityZone::Graveyard),
        zone_change_reason: ZoneChangeReasonFilter::Any,
        object_filter: Some(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Creature,
        ])),
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::AttachedObject,
        resolution_payment: None,
        resolution_sacrifice: None,
    }
}

pub(crate) fn attached_combat_damage_search() -> (AbilityAst, &'static str, &'static str) {
    let trigger = TriggerSpec {
        event: TriggerEventKind::Damage,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: ZoneChangeReasonFilter::Any,
        object_filter: Some(TargetSpecPredicate::Player),
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::AttachedCombatDamageRecipient,
        resolution_payment: None,
        resolution_sacrifice: None,
    };
    (
        trigger_ast(
            trigger,
            vec![EffectSpec::Primitive(
                crate::EffectPrimitive::SearchRegion {
                    plan: LibrarySearchPlan::BasicLandToBattlefield { tapped: true },
                    destination: ZoneMoveDestination::SourceControllerBattlefield,
                    optional: true,
                },
            )],
        ),
        "trigger.attached_combat_damage_optional_basic_land_search",
        "trigger.attached_combat_damage_basic_land_search",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        AbilityAst, CounterKind, EffectRecipient, EffectSpec, LibrarySearchPlan,
        TargetSpecPredicate, TriggerControllerScope, TriggerEffect, TriggerEventKind,
        TriggerPlayer, TriggerStep, TriggerSubject, ZoneMoveDestination,
    };

    fn assert_attached_counter_upkeep_damage(ability: &crate::CompiledAbility) {
        let ast = &ability.ast;
        assert!(matches!(
            ast,
            AbilityAst::TriggeredEffects { trigger, effects, .. }
                if trigger.event == TriggerEventKind::StepOrPhase
                    && trigger.step == Some(TriggerStep::Upkeep)
                    && trigger.controller_scope == TriggerControllerScope::AttachedController
                    && trigger.subject == TriggerSubject::AttachedObject
                    && effects == &[EffectSpec::SourceCounterDamage {
                        counter: CounterKind::Infection,
                        recipient: EffectRecipient::ActivePlayer,
                    }]
        ));
    }

    fn assert_attached_death_damage_from_source_counter_count(ability: &crate::CompiledAbility) {
        let ast = &ability.ast;
        assert!(matches!(
            ast,
            AbilityAst::TriggeredEffects { trigger, targets, effects, .. }
                if trigger.event == TriggerEventKind::ZoneChange
                    && trigger.subject == TriggerSubject::AttachedObject
                    && trigger.to_zone == Some(crate::AbilityZone::Graveyard)
                    && targets.len() == 1
                    && targets[0].predicate == TargetSpecPredicate::Any
                    && effects == &[EffectSpec::SourceCounterDamage {
                        counter: CounterKind::Fuse,
                        recipient: EffectRecipient::Target,
                    }]
        ));
    }

    fn assert_attached_combat_damage_optional_tapped_land_search(ability: &crate::CompiledAbility) {
        let ast = &ability.ast;
        assert!(matches!(
            ast,
            AbilityAst::TriggeredEffects { trigger, effects, .. }
                if trigger.event == TriggerEventKind::Damage
                    && trigger.subject == TriggerSubject::AttachedCombatDamageRecipient
                    && trigger.object_filter == Some(TargetSpecPredicate::Player)
                    && effects == &[EffectSpec::Primitive(crate::EffectPrimitive::SearchRegion {
                        plan: LibrarySearchPlan::BasicLandToBattlefield { tapped: true },
                        destination: ZoneMoveDestination::SourceControllerBattlefield,
                        optional: true,
                    })]
        ));
    }

    fn assert_attached_death_fixed_damage_to_creature_controller(ability: &crate::CompiledAbility) {
        let ast = &ability.ast;
        assert!(matches!(
            ast,
            AbilityAst::TriggeredEffects { trigger, effects, .. }
                if trigger.subject == TriggerSubject::AttachedObject
                    && effects == &[EffectSpec::TriggerPlayerChange {
                        effect: TriggerEffect::DealDamage {
                            player: TriggerPlayer::SubjectController,
                            amount: 3,
                        },
                    }]
        ));
    }

    pub(crate) fn assigned_aura_trigger_cards_compile_from_oracle_text() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let cases: [(_, _, _, _, _, _, fn(&crate::CompiledAbility)); 4] = [
            (
                "00000000-0000-4000-8000-000000000186",
                "Incendiary",
                "{R}",
                vec!["R"],
                "Enchant creature\nAt the beginning of your upkeep, you may put a fuse counter on this Aura.\nWhen enchanted creature dies, this Aura deals X damage to any target, where X is the number of fuse counters on this Aura.",
                "trigger.attached_death_source_counter_damage_target",
                assert_attached_death_damage_from_source_counter_count,
            ),
            (
                "00000000-0000-4000-8000-000000000187",
                "Festering Wound",
                "{1}{B}",
                vec!["B"],
                "Enchant creature\nAt the beginning of your upkeep, you may put an infection counter on this Aura.\nAt the beginning of the upkeep of enchanted creature's controller, this Aura deals X damage to that player, where X is the number of infection counters on this Aura.",
                "trigger.attached_controller_upkeep_source_counter_damage",
                assert_attached_counter_upkeep_damage,
            ),
            (
                "00000000-0000-4000-8000-000000000188",
                "Impending Doom",
                "{2}{R}",
                vec!["R"],
                "Enchant creature\nEnchanted creature gets +3/+3 and attacks each combat if able.\nWhen enchanted creature dies, this Aura deals 3 damage to that creature's controller.",
                "trigger.attached_death_source_damage_controller",
                assert_attached_death_fixed_damage_to_creature_controller,
            ),
            (
                "e48d3de9-a5e0-4a69-8377-9e3ad5fc5b77",
                "One with Nature",
                "{G}",
                vec!["G"],
                "Enchant creature\nWhenever enchanted creature deals combat damage to a player, you may search your library for a basic land card, put that card onto the battlefield tapped, then shuffle.",
                "trigger.attached_combat_damage_basic_land_search",
                assert_attached_combat_damage_optional_tapped_land_search,
            ),
        ];
        for (oracle_id, name, mana_cost, colors, oracle_text, mechanic, check) in cases {
            let source = serde_json::json!({
                "oracle_id": oracle_id,
                "name": name,
                "layout": "normal",
                "mana_cost": mana_cost,
                "type_line": "Enchantment — Aura",
                "oracle_text": oracle_text,
                "colors": colors,
                "keywords": ["Enchant"]
            })
            .to_string();
            let compiled = crate::compile_json_line(&source, &ruleset)
                .unwrap_or_else(|error| panic!("{name}: {error:?}"));
            let ability = compiled
                .abilities
                .iter()
                .find(|ability| ability.mechanic_id == mechanic)
                .unwrap_or_else(|| panic!("{name}: missing {mechanic}"));
            check(ability);
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .unwrap_or_else(|error| panic!("{name} link: {error:?}"));
            let catalog = crate::build_catalog(vec![compiled], &linked)
                .unwrap_or_else(|error| panic!("{name} catalog: {error:?}"));
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{name}: {:?}", rendered.errors);
            assert_eq!(
                crate::normalize_oracle_for_comparison(
                    &rendered.plain_text(&catalog).expect("rules text"),
                    &[]
                ),
                crate::normalize_oracle_for_comparison(oracle_text, &[]),
                "{name} rules text"
            );
        }
    }
}
