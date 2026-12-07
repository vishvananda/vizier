use crate::{
    CharacteristicCount, CharacteristicExpression, EffectSpec, ReminderPolicy, RulesTextRenderer,
};

pub(super) fn all_graveyard_card_count_compiles_decodes_and_renders() {
    let oracle_text = "Lord of Extinction's power and toughness are each equal to the number of cards in all graveyards.";
    let source = format!(
        r#"{{"oracle_id":"ea5e3401-bd6c-47bb-a52a-8eec5f09455d","name":"Lord of Extinction","layout":"normal","mana_cost":"{{3}}{{B}}{{G}}","type_line":"Creature — Elemental","oracle_text":"{oracle_text}","power":"*","toughness":"*"}}"#
    );
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_json_line(&source, &ruleset).expect("all-card graveyard count");
    let ability = compiled.abilities.last().expect("characteristic ability");
    let count = CharacteristicExpression::Count(CharacteristicCount::AllGraveyardCards);
    let expected = EffectSpec::Primitive(crate::EffectPrimitive::DefineCharacteristics {
        definitions: crate::CharacteristicValues {
            values: [Some(count.clone()), Some(count)],
            keys: std::marker::PhantomData,
        },
    });
    assert_eq!(ability.spec.effects.as_slice(), [expected]);

    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert_eq!(
        report.plain_text(&catalog).expect("rendered rules text"),
        oracle_text
    );
}
