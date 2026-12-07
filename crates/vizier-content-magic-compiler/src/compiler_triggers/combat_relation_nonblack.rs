use crate::{ManaColor, PermanentType, TargetSpecPredicate};

pub(crate) fn creature_excluding_black() -> TargetSpecPredicate {
    TargetSpecPredicate::PermanentCharacteristics {
        required_types: vec![PermanentType::Creature],
        required_supertypes: Vec::new(),
        required_subtypes: Vec::new(),
        required_keywords: Vec::new(),
        required_colors: Vec::new(),
        excluded_types: Vec::new(),
        excluded_colors: vec![ManaColor::Black],
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: crate::TargetSpecControllerRelation::Any,
        owner: crate::TargetSpecOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons: Vec::new(),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(crate) fn nonblack_delayed_destroy_compiles_and_renders() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000d12","name":"Generic Nonblack Hunter","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Horror","oracle_text":"Whenever this creature blocks or becomes blocked by a nonblack creature, destroy that creature at end of combat.","power":"2","toughness":"2","colors":["B"]}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("combat trigger");
        assert_eq!(
            compiled.abilities[0]
                .spec
                .trigger
                .as_ref()
                .unwrap()
                .object_filter,
            Some(creature_excluding_black())
        );
        assert!(compiled.abilities.iter().any(|ability| {
            ability.program.kind == vizier_rules::ProgramKind::TriggerResolution
        }));

        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("round trip");
        assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), bytes);
        let mut catalog = loaded.catalog;
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rendered rules text"),
            "Whenever this creature blocks or becomes blocked by a nonblack creature, destroy that creature at end of combat."
        );
        let trigger = catalog.abilities[0].trigger.as_mut().expect("trigger");
        let Some(crate::TargetPredicate::PermanentCharacteristics {
            excluded_colors, ..
        }) = &mut trigger.object_filter
        else {
            panic!("nonblack predicate")
        };
        *excluded_colors = vec![ManaColor::Green];
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(
            !rendered.is_complete(),
            "must not render an arbitrary excluded color as nonblack"
        );
    }
}
