pub(super) mod tests {
    use crate::{PermanentType, ReminderPolicy, RulesTextRenderer, StaticRestriction};

    pub(in crate::compiler_static_replacement) fn assert_opposing_type_lists_compile_to_one_typed_restriction()
     {
        for (text, types) in [
            (
                "Creatures your opponents control enter tapped.",
                vec![PermanentType::Creature],
            ),
            (
                "Artifacts, creatures, and lands your opponents control enter tapped.",
                vec![
                    PermanentType::Artifact,
                    PermanentType::Creature,
                    PermanentType::Land,
                ],
            ),
            (
                "Artifacts and lands your opponents control enter tapped.",
                vec![PermanentType::Artifact, PermanentType::Land],
            ),
        ] {
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-000000000874","name":"Generic Opponent Entry Rule","layout":"normal","mana_cost":"{{2}}","type_line":"Enchantment","oracle_text":"{text}"}}"#
            );
            let compiled =
                crate::compile_oracle_fixture(&source, &crate::default_ruleset().expect("ruleset"))
                    .expect("opposing type entry rule");
            assert_eq!(
                compiled.abilities[0].mechanic_id,
                "replacement.opponents_permanent_types_enter_tapped"
            );
            assert_eq!(
                crate::decode_static_restriction(&compiled.abilities[0].program),
                Ok(StaticRestriction::OpponentsPermanentTypesEnterTapped {
                    permanent_types: types
                })
            );
            let ruleset = crate::ruleset_for_cards(
                &crate::default_ruleset().expect("ruleset"),
                std::slice::from_ref(&compiled),
            )
            .expect("linked ruleset");
            let catalog = crate::build_catalog(vec![compiled], &ruleset).expect("catalog");
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.errors.is_empty(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).expect("rendered text"), text);
        }
    }
}
