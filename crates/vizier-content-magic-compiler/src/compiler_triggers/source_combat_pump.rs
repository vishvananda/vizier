use crate::{
    AbilityAst, EffectDuration, EffectRecipient, EffectSpec, SourceTapCondition,
    TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};

pub(crate) fn source_attack_pump(
    power: crate::NumberExpr,
    toughness: crate::NumberExpr,
) -> AbilityAst {
    crate::ability_spec::trigger_ast_with_duration(
        source_attack_spec(),
        vec![EffectSpec::Pump {
            power,
            toughness,
            recipient: EffectRecipient::Source,
        }],
        Some(EffectDuration::UntilEndOfTurn),
    )
}

pub(crate) fn source_attack_spec() -> TriggerSpec {
    TriggerSpec {
        observation_condition: None,
        event: TriggerEventKind::AttackersDeclared,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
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
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{CatalogRulesTextPolicy, TriggerEventKind, decode_attacks_self_pump};

    pub(crate) fn assert_attack_pump_shape_contract() {
        for (power, toughness) in [(1, 1), (2, 0), (0, 3), (3, -3), (5, 0)] {
            let text = format!(
                "Whenever this creature attacks, it gets {power:+}/{toughness:+} until end of turn."
            );
            let source = serde_json::json!({
                "oracle_id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
                "name": "Generic Attack Pump", "layout": "normal", "mana_cost": "{3}",
                "type_line": "Artifact Creature — Construct", "power": "2", "toughness": "5",
                "oracle_text": text,
            });
            let ruleset = crate::default_ruleset().unwrap();
            let card = crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
            let compiled = crate::compile_catalog(
                &ruleset,
                vec![card],
                None,
                CatalogRulesTextPolicy::AllowSyntheticOverlay,
            )
            .unwrap()
            .catalog;
            let ability = &compiled.abilities[0];
            assert_eq!(
                decode_attacks_self_pump(&compiled, ability),
                Some((power, toughness))
            );
            let mut changed = ability.clone();
            changed.trigger.as_mut().unwrap().event = TriggerEventKind::ExertedAsAttacker;
            assert_eq!(decode_attacks_self_pump(&compiled, &changed), None);
            let mut changed = ability.clone();
            changed.active_zones.zones.clear();
            assert_eq!(decode_attacks_self_pump(&compiled, &changed), None);
            let mut changed = ability.clone();
            changed.trigger.as_mut().unwrap().exclude_source = true;
            assert_eq!(decode_attacks_self_pump(&compiled, &changed), None);
            let mut changed = ability.clone();
            changed.programs.continuous.clear();
            assert_eq!(decode_attacks_self_pump(&compiled, &changed), None);
        }
    }
}
