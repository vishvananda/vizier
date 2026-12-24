//! Damage triggers that sacrifice the Aura attached to the damaged object.

#[cfg(test)]
use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerEventKind,
    TriggerSpec, TriggerSubject,
};

#[cfg(test)]
pub(crate) fn trigger() -> (AbilityAst, &'static str, &'static str) {
    let trigger = TriggerSpec {
        event: TriggerEventKind::Damage,
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        additional_events: Vec::new(),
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
        subject: TriggerSubject::DamagedAttachedObject,
        resolution_payment: None,
        resolution_sacrifice: None,
    };
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice],
        ),
        "trigger.attached_creature_damaged_sacrifice_aura",
        "trigger.attached_damage_sacrifice_aura",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn damaged_enchanted_creature_sacrifices_its_aura() {
        let (ability, syntax, mechanic) = trigger();
        let AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } = ability
        else {
            panic!("triggered effects");
        };
        assert_eq!(trigger.event, TriggerEventKind::Damage);
        assert_eq!(trigger.subject, TriggerSubject::DamagedAttachedObject);
        assert_eq!(trigger.controller_scope, TriggerControllerScope::Any);
        assert_eq!(effects, [EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice]);
        assert_eq!(syntax, "trigger.attached_creature_damaged_sacrifice_aura");
        assert_eq!(mechanic, "trigger.attached_damage_sacrifice_aura");
    }

    pub(crate) fn sleep_magic_compiles_all_four_oracle_abilities() {
        let ruleset = crate::default_ruleset().expect("default ruleset");
        let source = r#"{"oracle_id":"33d6f4f0-e1ad-4363-a012-46a1bd9daeb7","name":"Sleep Magic","layout":"normal","mana_cost":"{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhen this Aura enters, tap enchanted creature.\nEnchanted creature doesn't untap during its controller's untap step.\nWhen enchanted creature is dealt damage, sacrifice this Aura.","keywords":["Enchant"]}"#;
        let compiled = vec![
            crate::compile_oracle_fixture(source, &ruleset)
                .unwrap_or_else(|error| panic!("Sleep Magic should compile: {error:?}")),
        ];
        assert_eq!(compiled[0].abilities.len(), 4);
        let evidence = crate::draft_evidence(&compiled).expect("Sleep Magic evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence)
            .expect("Sleep Magic artifact");
        let pack = crate::load_cardpack(&artifact).expect("Sleep Magic cardpack");
        let card = &pack.catalog.cards[0];
        for face in &card.faces {
            let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                .render_face(card.id, *face);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert!(
                report
                    .plain_text(&pack.catalog)
                    .expect("plain rules text")
                    .contains("When enchanted creature is dealt damage, sacrifice this Aura.")
            );
        }
    }
}
