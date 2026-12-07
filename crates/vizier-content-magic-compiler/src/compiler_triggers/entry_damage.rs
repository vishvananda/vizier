use crate::{
    AbilityAst, AbilityZone, EffectRecipient, EffectSpec, NumberExpr, PermanentType,
    SourceTapCondition, TargetSpecPredicate, TriggerControllerScope, TriggerSpec, TriggerSubject,
};

pub(crate) fn entry_trigger(source_type: Option<PermanentType>) -> TriggerSpec {
    TriggerSpec {
        event: crate::TriggerEventKind::ZoneChange,
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        additional_events: Vec::new(),
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: Some(AbilityZone::Battlefield),
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: source_type.map(|kind| TargetSpecPredicate::PermanentTypes(vec![kind])),
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::Source,
        resolution_payment: None,
        resolution_sacrifice: None,
    }
}

pub(crate) fn targeted_entry(
    source_type: Option<PermanentType>,
    predicate: TargetSpecPredicate,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        targeted_trigger_ast(entry_trigger(source_type), predicate, amount),
        "trigger.source_enters_target_damage",
        "trigger.source_entry_target_damage",
    )
}

pub(crate) fn targeted_attack(
    predicate: TargetSpecPredicate,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = entry_trigger(None);
    trigger.event = crate::TriggerEventKind::AttackersDeclared;
    trigger.to_zone = None;
    (
        targeted_trigger_ast(trigger, predicate, amount),
        "trigger.source_attacks_target_damage",
        "trigger.source_event_target_damage",
    )
}

pub(crate) fn targeted_departure(
    predicate: TargetSpecPredicate,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = entry_trigger(None);
    trigger.from_zone = Some(AbilityZone::Battlefield);
    trigger.to_zone = None;
    (
        targeted_trigger_ast(trigger, predicate, amount),
        "trigger.source_leaves_target_damage",
        "trigger.source_event_target_damage",
    )
}

pub(super) fn targeted_trigger_ast(
    trigger: TriggerSpec,
    predicate: TargetSpecPredicate,
    amount: i64,
) -> AbilityAst {
    crate::ability_spec::trigger_ast_with_targets(
        trigger,
        vec![crate::ability_spec::one(predicate)],
        vec![EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Constant(amount),
            recipient: EffectRecipient::Target,
        })],
    )
}

#[cfg(test)]
pub(crate) mod tests {

    pub(crate) fn entry_damage_compiles_and_renders_from_typed_ability() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (index, (text, recipient)) in [
            (
                "When this creature enters, it deals 1 damage to any target.",
                "any_target",
            ),
            (
                "When this creature enters, it deals 2 damage to target creature.",
                "target_creature",
            ),
            (
                "When this creature enters, it deals 3 damage to you.",
                "you",
            ),
            (
                "When this creature enters, it deals 4 damage to target player or planeswalker.",
                "target_player_or_planeswalker",
            ),
            (
                "When this creature enters, it deals 5 damage to target opponent.",
                "target_opponent",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let source = serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-{:012}", 2700 + index),
                "name": format!("Generic Entry Damager {index}"),
                "layout": "normal", "mana_cost": "{R}", "type_line": "Creature — Goblin",
                "oracle_text": text, "power": "2", "toughness": "2",
            })
            .to_string();
            let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect(text);
            let linked =
                crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
            let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
            let ability = catalog.ability(catalog.faces[0].abilities[0]).unwrap();
            assert_eq!(
                crate::decode_source_entry_damage(&catalog, ability),
                Some((recipient, i64::try_from(index).unwrap() + 1))
            );
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.errors.is_empty(), "{:#?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
        }
    }
}
