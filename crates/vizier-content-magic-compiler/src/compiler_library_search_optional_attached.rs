//! Optional basic-land searches for attached-object combat damage triggers.
use crate::{
    AbilityKind, AbilitySpec, EffectSpec, LibrarySearchPlan, TriggerEventKind, TriggerSubject,
    ZoneMoveDestination,
};
use vizier_rules::Program;

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let trigger = spec.trigger.as_ref()?;
    if spec.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::Damage
        || trigger.subject != TriggerSubject::AttachedCombatDamageRecipient
    {
        return None;
    }
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::SearchRegion {
            plan: LibrarySearchPlan::BasicLandToBattlefield { tapped: true },
            destination: ZoneMoveDestination::SourceControllerBattlefield,
            optional: true,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };

    Some(vizier_content_magic::optional_basic_land_search::program(
        true,
        vizier_rules::ProgramKind::TriggerResolution,
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
        normalize_oracle_for_comparison, ruleset_for_cards,
    };
    use vizier_rules::{ActionKind, DecisionKind, Operation, ProgramKind, SelectorKind};

    pub(crate) fn optional_attached_combat_damage_search_asks_and_shuffles_only_if_accepted() {
        for tapped in [false, true] {
            let program = vizier_content_magic::optional_basic_land_search::program(
                tapped,
                ProgramKind::TriggerResolution,
            );
            assert_eq!(
                vizier_content_magic::optional_basic_land_search::tapped(&program),
                Some(tapped)
            );
            let mut changed = program.clone();
            changed.operations.insert(0, Operation::Return);
            assert_eq!(
                vizier_content_magic::optional_basic_land_search::tapped(&changed),
                None
            );
            let mut changed = program;
            changed.required_capabilities.clear();
            assert_eq!(
                vizier_content_magic::optional_basic_land_search::tapped(&changed),
                None
            );
        }
        let ruleset = default_ruleset().expect("ruleset");
        let oracle_text = "Enchant creature\nWhenever enchanted creature deals combat damage to a player, you may search your library for a basic land card, put that card onto the battlefield tapped, then shuffle.";
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000000184",
            "name":"Any Aura Search",
            "layout":"normal",
            "mana_cost":"{G}",
            "type_line":"Enchantment — Aura",
            "oracle_text":oracle_text,
            "colors":["G"],
            "keywords":["Enchant"]
        })
        .to_string();
        let compiled = compile_json_line(&source, &ruleset).expect("Aura search");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.program.kind == ProgramKind::TriggerResolution)
            .expect("combat damage trigger");

        assert!(matches!(
            ability.program.operations.as_slice(),
            [
                Operation::Capture { value: controller, .. },
                Operation::Select {
                    selector: SelectorKind::BooleanOptions,
                    maximum: 2,
                    ..
                },
                Operation::Choose {
                    kind: DecisionKind::Boolean,
                    continuation_slot: 0,
                    ..
                },
                Operation::ConstBool { value: true, .. },
                Operation::If {
                    then_operations,
                    else_operations,
                    ..
                },
                Operation::Return,
            ] if *controller == ability.program.parameters[0] && matches!(then_operations.as_slice(), [
                Operation::ApplyAction {
                    kind: ActionKind::SearchBasicLandToBattlefield,
                    continuation_slot: Some(1),
                    ..
                },
                Operation::ApplyAction {
                    kind: ActionKind::ShuffleLibrary,
                    continuation_slot: None,
                    ..
                },
            ]) && else_operations.is_empty()
        ));

        let base = default_ruleset().expect("ruleset");
        let linked = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("link");
        let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            normalize_oracle_for_comparison(
                &rendered.plain_text(&catalog).expect("rules text"),
                &[]
            ),
            normalize_oracle_for_comparison(oracle_text, &[]),
        );
    }
}
