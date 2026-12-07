#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        BasePowerToughnessValue, CardTypeChangeMode, EffectDuration, EffectRecipient, EffectSpec,
        ManaColor, NumberExpr, PermanentType,
    };

    pub(crate) fn genju_animation_is_typed_as_an_attached_black_spirit_with_a_granted_pump() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000066","name":"Generic Swamp Genju","layout":"normal","mana_cost":"{B}","type_line":"Enchantment — Aura","keywords":["Enchant"],"oracle_text":"Enchant Swamp\n{2}: Until end of turn, enchanted Swamp becomes a 2/2 black Spirit creature with \"{B}: This creature gets +1/+1 until end of turn.\" It's still a land.\nWhen enchanted Swamp is put into a graveyard, you may return this card from your graveyard to your hand."}"#;
        let compiled = crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
            .expect("attached land animation");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
            .expect("animation ability");
        assert!(ability.spec.uses_attached_object());
        assert_eq!(ability.spec.duration, Some(EffectDuration::UntilEndOfTurn));
        assert!(matches!(
            ability.spec.effects.as_slice(),
            [
                EffectSpec::ChangeCardTypes {
                    recipient: EffectRecipient::AttachedObject,
                    card_types,
                    subtype: Some(subtype),
                    type_change: CardTypeChangeMode::RetainExisting,
                },
                EffectSpec::SetColor(ManaColor::Black),
                EffectSpec::Primitive(crate::EffectPrimitive::SetBaseCharacteristics {
                    recipient: EffectRecipient::AttachedObject,
                    value: BasePowerToughnessValue::Fixed {
                        power: NumberExpr::Constant(2),
                        toughness: Some(NumberExpr::Constant(2)),
                    },
                }),
                EffectSpec::GiveAbility {
                    recipient: EffectRecipient::AttachedObject,
                    ..
                },
            ] if card_types == &[PermanentType::Creature] && subtype == "Spirit"
        ));
        assert!(compiled.abilities.iter().any(|ability| {
            ability.spec.kind == crate::AbilityKind::Triggered
                && ability.spec.trigger.as_ref().is_some_and(|trigger| {
                    trigger.subject == crate::TriggerSubject::AttachedObject
                        && trigger.object_filter
                            == Some(crate::TargetSpecPredicate::PermanentSubtype(
                                "Swamp".to_owned(),
                            ))
                })
                && crate::compiler_triggers::attached_zone_change_return::optional(&ability.spec)
                    == Some(true)
        }));
        let ruleset = crate::default_ruleset().expect("ruleset");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rendered text"),
            "Enchant Swamp\n{2}: Until end of turn, enchanted Swamp becomes a 2/2 black Spirit creature with \"{B}: This creature gets +1/+1 until end of turn.\" It's still a land.\nWhen enchanted Swamp is put into a graveyard, you may return this card from your graveyard to your hand."
        );
    }
}
