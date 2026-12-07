use crate::{AbilityAst, EffectRecipient, EffectSpec, PermanentType, StaticPermanentEffect};

pub(crate) fn imprisoned_moon_oracle_text_compiles_through_generic_owners() {
    let text = "Enchant creature, land, or planeswalker\nEnchanted permanent is a colorless land with \"{T}: Add {C}\" and loses all other card types and abilities.";
    let source = serde_json::json!({
        "oracle_id": "339a7418-9a29-4eae-a3c2-ea590d175936",
        "name": "Imprisoned in the Moon",
        "layout": "normal",
        "type_line": "Enchantment — Aura",
        "oracle_text": text,
        "keywords": ["Enchant"]
    })
    .to_string();
    let rules = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_json_line(&source, &rules)
        .unwrap_or_else(|failure| panic!("Oracle compilation failed: {:#?}", failure.diagnostics));
    assert!(
        super::lower_composed(&compiled.abilities[1].spec).is_some(),
        "attached transformation was not lowered: {:#?}",
        compiled.abilities[1].spec
    );
    assert_attached_colorless_land_replacement(&compiled);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled))
        .expect("link compiled card ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("build catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rendered Oracle text"),
        text
    );
}

fn assert_attached_colorless_land_replacement(card: &crate::CompiledCard) {
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability
                .spec
                .effects
                .iter()
                .any(|effect| matches!(effect, EffectSpec::GiveAbility { .. }))
        })
        .expect("attached colorless land transformation");
    let ast = &ability.ast;
    assert!(matches!(
        ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [
                EffectSpec::StaticSelectedPermanentEffects { effects, .. },
                EffectSpec::GiveAbility {
                    recipient: EffectRecipient::AttachedObject,
                    ..
                }
            ] if matches!(effects.as_slice(), [
                StaticPermanentEffect::ChangeCardTypes {
                    card_types,
                    subtype: None,
                    type_change: crate::CardTypeChangeMode::Replace,
                },
                StaticPermanentEffect::SetColors(colors),
                StaticPermanentEffect::RemoveAllAbilities,
            ] if card_types == &[PermanentType::Land] && colors.is_empty()))
    ));
}
