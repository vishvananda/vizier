use crate::{EffectSpec, TriggerEventKind};

pub(super) fn lower_state_trigger(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    let trigger = spec.trigger.as_ref()?;
    if trigger.event != TriggerEventKind::StateTrigger || !spec.targets.is_empty() {
        return None;
    }
    let Some(crate::TriggerObservationCondition::PermanentSet(
        crate::EffectCondition::ObjectSetNonEmpty(observed),
    )) = &trigger.observation_condition
    else {
        return None;
    };
    let [
        EffectSpec::SacrificeObjectSet {
            selector,
            count: None,
            otherwise,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (selector == observed.as_ref() && selector.original_expansion.is_some() && otherwise.is_empty())
        .then(vizier_content_magic::captured_set_sacrifice::program)
}

#[cfg(test)]
mod tests {
    #[test]
    fn expansion_consumers_compile_and_render_from_typed_programs() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let city_oracle = "Whenever one or more other nontoken permanents with a name originally printed in the Arabian Nights expansion are on the battlefield, their controllers sacrifice them.\nPlayers can't cast spells or play lands with a name originally printed in the Arabian Nights expansion.";
        let city_source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-000000000401","name":"Generic Bottle","original_set_codes":["ARN"],"layout":"normal","mana_cost":"{{2}}","type_line":"Artifact","oracle_text":"{}"}}"#,
            city_oracle.replace('\n', "\\n")
        );
        let sylex_oracle = "{1}, {T}: Each nontoken permanent with a name originally printed in the Antiquities expansion is sacrificed by its controller.";
        let sylex_source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-000000000402","name":"Generic Sylex","original_set_codes":["ATQ"],"layout":"normal","mana_cost":"{{4}}","type_line":"Artifact","oracle_text":"{sylex_oracle}"}}"#,
        );
        let city = crate::compile_oracle_fixture(&city_source, &ruleset).expect("state consumer");
        let sylex =
            crate::compile_oracle_fixture(&sylex_source, &ruleset).expect("activated consumer");
        assert_eq!(city.abilities.len(), 2);
        assert!(city.abilities[0].condition_program.is_none());
        assert!(
            city.abilities[0]
                .spec
                .trigger
                .as_ref()
                .expect("trigger")
                .observation_condition
                .is_some()
        );
        let linked = crate::ruleset_for_cards(&ruleset, &[city.clone(), sylex.clone()])
            .expect("linked rules");
        let catalog = crate::build_catalog(vec![city, sylex], &linked).expect("catalog");
        for (oracle_id, expected) in [
            ("00000000-0000-4000-8000-000000000401", city_oracle),
            ("00000000-0000-4000-8000-000000000402", sylex_oracle),
        ] {
            let card = catalog
                .id_for_oracle(oracle_id)
                .and_then(|id| catalog.card(id))
                .expect("consumer card");
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(card.id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).expect("rules text"), expected);
        }
    }
}
