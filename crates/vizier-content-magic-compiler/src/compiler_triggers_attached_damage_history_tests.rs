use crate::{CounterKind, EffectSpec, TriggerSubject};

pub(super) fn vampiric_embrace_compiles_and_renders_through_generic_owners() {
    let text = "Enchant creature\nEnchanted creature gets +2/+2 and has flying.\nWhenever a creature dealt damage by enchanted creature this turn dies, put a +1/+1 counter on that creature.";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000932",
        "name": "Generic Attached Damage Counter",
        "layout": "normal",
        "mana_cost": "{2}{B}{B}",
        "type_line": "Enchantment — Aura",
        "oracle_text": text,
    })
    .to_string();
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("compiled aura");
    let ability = compiled.abilities.last().expect("damage history trigger");
    let trigger = ability.spec.trigger.as_ref().expect("trigger selector");
    assert_eq!(
        trigger.subject,
        TriggerSubject::DamagedByAttachedSourceThisTurn
    );
    assert_eq!(
        ability.spec.effects,
        [EffectSpec::Primitive(
            crate::EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(CounterKind::PlusOnePlusOne),
                amount: crate::CounterChangeAmount::Fixed(1),
                recipient: crate::EffectRecipient::AttachedObject,
            }
        )]
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:#?}", report.errors);
    assert_eq!(report.plain_text(&catalog).expect("rules text"), text);
}
