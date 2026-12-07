use crate::{
    AbilityZone, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, PermanentType,
    TargetSpecPredicate, TriggerSubject,
};

pub(crate) fn land_entry_damage_round_trips_with_tapped_and_mana_clauses() {
    let ruleset = crate::default_ruleset().unwrap();
    for (index, (text, amount, predicate)) in [
        (
            "When this land enters, it deals 2 damage to target player or planeswalker.\n{T}: Add {C}.",
            2,
            TargetSpecPredicate::PlayerOrPlaneswalker,
        ),
        (
            "This land enters tapped.\nWhen this land enters, it deals 1 damage to target opponent.\n{T}: Add {R} or {W}.",
            1,
            TargetSpecPredicate::OpponentPlayer,
        ),
        (
            "When this land enters, it deals 3 damage to target creature.",
            3,
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
        ),
        (
            "When this land enters, it deals 4 damage to any target.",
            4,
            TargetSpecPredicate::Any,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012}", 7500 + index),
            "name": format!("Generic Entry Damage Land {index}"),
            "layout": "normal", "type_line": "Land — Desert", "oracle_text": text,
        }).to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect(text);
        let ability = compiled.abilities.iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Triggered)
            .expect("land entry trigger");
        let trigger = ability.spec.trigger.as_ref().expect("entry observation");
        assert_eq!(trigger.subject, TriggerSubject::Source);
        assert_eq!(trigger.to_zone, Some(AbilityZone::Battlefield));
        assert_eq!(
            trigger.object_filter,
            Some(TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land]))
        );
        assert_eq!(ability.spec.targets.len(), 1);
        assert_eq!(ability.spec.targets[0].predicate, predicate);
        assert!(matches!(
            ability.spec.effects.as_slice(),
            [EffectSpec::Primitive(EffectPrimitive::DealDamage {
                amount: NumberExpr::Constant(damage),
                recipient: EffectRecipient::Target,
                ..
            })] if *damage == amount
        ));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.errors.is_empty(), "{:#?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}
