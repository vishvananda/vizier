//! Young Hero grants its host a normal attack trigger with an intervening bound.
use crate::{
    AbilityAst, CounterChangeAmount, CounterKind, EffectPrimitive, EffectRecipient, EffectSpec,
    StaticPermanentSelector, TriggerConditionSpec,
};

pub(super) fn grant(selector: StaticPermanentSelector) -> AbilityAst {
    let (granted, syntax, mechanic) = attack_counter(3);
    AbilityAst::StaticGrantAbility {
        condition: None,
        selector,
        granted: Box::new(granted),
        granted_syntax: syntax,
        granted_mechanic: mechanic,
        granted_ability_ordinal: 0,
    }
}

fn attack_counter(maximum: i64) -> (AbilityAst, &'static str, &'static str) {
    let trigger = Box::new(crate::TriggerSpec {
        event: crate::TriggerEventKind::AttackersDeclared,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: crate::SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: Some(TriggerConditionSpec::SourceToughnessAtMost(maximum)),
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: crate::TriggerControllerScope::Any,
        exclude_source: false,
        subject: crate::TriggerSubject::Source,
        resolution_payment: None,
        resolution_sacrifice: None,
    });
    (
        AbilityAst::TriggeredEffects {
            trigger,
            active_zones: vec![crate::AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(
                EffectPrimitive::ChangeObjectCounters {
                    optional: false,
                    counter: Some(CounterKind::PlusOnePlusOne),
                    amount: CounterChangeAmount::Fixed(1),
                    recipient: EffectRecipient::Source,
                },
            )],
            duration: None,
        },
        "trigger.source_attacks_toughness_counter",
        "counter.source_attacks_toughness_bound",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{ReminderPolicy, RulesTextRenderer};

    pub(crate) fn young_hero_body_round_trips_and_grants_intervening_attack_trigger() {
        let text = "Create a Young Hero Role token attached to target creature.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000009901",
            "name": "Generic Young Hero Maker", "layout": "normal",
            "type_line": "Sorcery", "oracle_text": text,
        })
        .to_string();
        let compiled =
            crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap()).unwrap();
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let renderer = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None);
        let report = renderer.render_card(pack.catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
        let token = &pack.catalog.tokens[0];
        assert_eq!(token.abilities.len(), 2);
        let report = renderer.render_current(token.name, &token.abilities, &token.keywords, &[]);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert!(
            report
                .plain_text(&pack.catalog)
                .unwrap()
                .contains("if its toughness is 3 or less")
        );
        let trigger = pack
            .catalog
            .abilities
            .iter()
            .find_map(|ability| ability.trigger.as_ref())
            .unwrap();
        assert_eq!(trigger.event, crate::TriggerEventKind::AttackersDeclared);
        assert_eq!(trigger.subject, crate::TriggerSubject::Source);
        assert_eq!(
            pack.catalog.program(trigger.condition_program.unwrap()),
            Some(&vizier_content_magic::source_toughness_condition::program(
                3
            ))
        );
    }
}
