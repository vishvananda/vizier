#[cfg(all(test, feature = "oracle-grammar"))]
mod tests {
    use crate::{AbilityZone, CatalogRulesTextPolicy, ReminderPolicy, RulesTextRenderer};

    #[test]
    fn optional_hand_permanent_uses_all_magic_permanent_types() {
        let oracle_text = "{3}: You may put a Minotaur permanent card from your hand onto the battlefield.\n{W}: Target Minotaur gains protection from blue until end of turn.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000e001",
            "name": "Generic Minotaur Aid",
            "layout": "normal",
            "type_line": "Artifact",
            "oracle_text": oracle_text,
        })
        .to_string();
        let rules = crate::default_ruleset().unwrap();
        let typed = crate::compile_oracle_fixture(&source, &rules).unwrap();
        // The fixed-color grant links a child program in addition to the two printed abilities.
        assert_eq!(typed.abilities.len(), 3);

        let catalog = crate::compile_catalog(
            &rules,
            vec![typed],
            None,
            CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap()
        .catalog;
        let choice = catalog
            .abilities
            .iter()
            .find_map(|ability| ability.resolution_object_choice.as_ref())
            .unwrap();
        let vizier_content_magic::TargetPredicate::ZoneCards {
            zone: AbilityZone::Hand,
            card_types,
            required_supertypes,
            required_subtypes,
        } = &choice.predicate
        else {
            panic!("hand card predicate");
        };
        assert_eq!(
            card_types.len(),
            vizier_content_magic::MAGIC_PERMANENT_CARD_TYPES.len()
        );
        for name in vizier_content_magic::MAGIC_PERMANENT_CARD_TYPES {
            assert!(card_types.contains(&catalog.registries.card_types.id_for(name).unwrap()));
        }
        assert!(required_supertypes.is_empty());
        assert_eq!(
            required_subtypes,
            &[catalog.registries.subtypes.id_for("Minotaur").unwrap()]
        );
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), oracle_text);
    }
}
