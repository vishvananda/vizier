//! Oracle syntax for goad's captured creature requirement.

use crate::{
    AbilityAst, EffectDuration, EffectRecipient, EffectSpec, PermanentType, SourceTapCondition,
    TargetSpecPredicate, TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};

fn goad_target() -> EffectSpec {
    EffectSpec::CreateRuleEffect {
        rule: vizier_rules::CapturedRuleKind::Goad,
        recipient: EffectRecipient::Target,
        // The goad rule itself fixes its expiry at the goader's next turn.
        duration: EffectDuration::Permanent,
    }
}

fn procedure(
    selection: crate::CapturedRuleSelection,
    optional: bool,
    cant_block: bool,
) -> EffectSpec {
    let mut rules = Vec::new();
    if cant_block {
        rules.push((
            vizier_rules::CapturedRuleKind::CantBlock,
            EffectDuration::UntilEndOfTurn,
        ));
    }
    rules.push((
        vizier_rules::CapturedRuleKind::Goad,
        EffectDuration::Permanent,
    ));
    EffectSpec::ApplyCapturedRules(crate::CapturedRuleProcedure {
        selection,
        rules,
        optional,
    })
}

pub(crate) fn goad_creature_spell(up_to_one: bool) -> (AbilityAst, &'static str, &'static str) {
    let mut target = crate::ability_spec::one(TargetSpecPredicate::PermanentTypes(vec![
        PermanentType::Creature,
    ]));
    let effect = if up_to_one {
        target.minimum = 0;
        procedure(
            crate::CapturedRuleSelection::LegalTargetGroup { maximum: 1 },
            false,
            false,
        )
    } else {
        goad_target()
    };
    (
        crate::ability_spec::spell_effects(vec![target], vec![effect], None),
        "spell.goad_target_creature",
        "combat.goad_target_creature",
    )
}

pub(crate) fn goad_other_creatures() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![procedure(
                crate::CapturedRuleSelection::CreaturesNotControlled,
                false,
                false,
            )],
            None,
        ),
        "spell.goad_all_other_creatures",
        "combat.goad_all_other_creatures",
    )
}

pub(crate) fn source_attacks_goad(
    target: TargetSpecPredicate,
) -> (AbilityAst, &'static str, &'static str) {
    let trigger = TriggerSpec {
        event: TriggerEventKind::AttackersDeclared,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::Source,
        resolution_payment: None,
        resolution_sacrifice: None,
    };
    (
        crate::ability_spec::trigger_ast_with_targets(
            trigger,
            vec![crate::ability_spec::one(target)],
            vec![goad_target()],
        ),
        "trigger.source_attacks_goad_opponent_creature",
        "combat.goad_target_creature",
    )
}

pub(crate) fn cant_block_then_goad() -> (AbilityAst, &'static str, &'static str) {
    let mut targets = crate::ability_spec::one(TargetSpecPredicate::PermanentTypes(vec![
        PermanentType::Creature,
    ]));
    targets.minimum = 0;
    targets.maximum = 3;
    (
        crate::ability_spec::spell_effects(
            vec![targets],
            vec![procedure(
                crate::CapturedRuleSelection::LegalTargetGroup { maximum: 3 },
                false,
                true,
            )],
            None,
        ),
        "spell.restrict_blocks_and_goad_up_to_three",
        "combat.goad_and_restrict_blocks",
    )
}

pub(crate) fn source_entry_optional_goad() -> (AbilityAst, &'static str, &'static str) {
    let trigger = TriggerSpec {
        event: TriggerEventKind::ZoneChange,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: Some(crate::AbilityZone::Battlefield),
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::Source,
        resolution_payment: None,
        resolution_sacrifice: None,
    };
    (
        crate::ability_spec::trigger_ast_with_targets(
            trigger,
            vec![crate::ability_spec::one(
                TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
            )],
            vec![procedure(crate::CapturedRuleSelection::Target, true, false)],
        ),
        "trigger.source_enters_may_goad_target_creature",
        "combat.goad_target_creature",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn goad_oracle_compiles_and_renders_from_typed_rule() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let sources = [
            r#"{"oracle_id":"00000000-0000-4000-8000-000000009701","name":"Generic Goad","layout":"normal","mana_cost":"{R}","type_line":"Sorcery","oracle_text":"Goad target creature."}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-000000009702","name":"Generic Kobold","layout":"normal","mana_cost":"{R}","type_line":"Creature — Kobold","oracle_text":"Whenever this creature attacks, goad target creature an opponent controls.","power":"1","toughness":"1"}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-000000009703","name":"Generic Mass Goad","layout":"normal","mana_cost":"{3}{R}","type_line":"Sorcery","oracle_text":"Goad all creatures you don't control."}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-000000009704","name":"Generic Optional Goad","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Homunculus","oracle_text":"When this creature enters, you may goad target creature.","power":"1","toughness":"1"}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-000000009705","name":"Generic Goad Group","layout":"normal","mana_cost":"{2}{R}","type_line":"Sorcery","oracle_text":"Up to three target creatures can't block this turn. Goad them."}"#,
            r#"{"oracle_id":"9b084cd4-cc21-4f3a-9ac5-1e1160a31aa6","name":"Disrupt Decorum","layout":"normal","mana_cost":"{2}{R}{R}","type_line":"Sorcery","oracle_text":"Goad all creatures you don't control. (Until your next turn, those creatures attack each combat if able and attack a player other than you if able.)","keywords":["Goad"]}"#,
            r#"{"oracle_id":"146de263-fece-4a00-ab67-35dc934165d8","name":"Jeering Homunculus","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Homunculus","oracle_text":"When this creature enters, you may goad target creature. (Until your next turn, that creature attacks each combat if able and attacks a player other than you if able.)","power":"0","toughness":"4","keywords":["Goad"]}"#,
            r#"{"oracle_id":"46f1618d-9c95-4a4b-9a20-7c378b811849","name":"Coronation of Chaos","layout":"normal","mana_cost":"{2}{R}","type_line":"Sorcery","oracle_text":"Up to three target creatures can't block this turn. Goad them. (Until your next turn, those creatures attack each combat if able and attack a player other than you if able.)","keywords":["Goad"]}"#,
            r#"{"oracle_id":"604c581e-c1ba-417c-b9de-182192cc85cb","name":"Taunting Kobold","layout":"normal","mana_cost":"{R}","type_line":"Creature — Kobold","oracle_text":"Haste\nWhenever this creature attacks, goad target creature an opponent controls. (Until your next turn, that creature attacks each combat if able and attacks a player other than you if able.)","power":"0","toughness":"1","keywords":["Goad","Haste"]}"#,
        ];
        let cards: Vec<_> = sources
            .into_iter()
            .map(|source| crate::compile_json_line(source, &ruleset).expect("goad compiles"))
            .collect();
        assert_eq!(
            cards[0].abilities[0].spec.targets[0].predicate,
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
        );
        assert!(matches!(
            &cards[1].abilities[0].spec.targets[0].predicate,
            TargetSpecPredicate::PermanentCharacteristics { required_types, controller, .. }
                if required_types == &[PermanentType::Creature]
                    && *controller == crate::TargetSpecControllerRelation::OpponentOfSourceController
        ));
        let catalog = crate::compile_catalog(
            &ruleset,
            cards,
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .expect("goad renders")
        .catalog;
        for card in &catalog.cards {
            let rendered = vizier_content_magic::RulesTextRenderer::new(
                &catalog,
                vizier_content_magic::ReminderPolicy::None,
            )
            .render_card(card.id);
            assert!(rendered.errors.is_empty(), "{:?}", rendered.errors);
        }
    }
}
