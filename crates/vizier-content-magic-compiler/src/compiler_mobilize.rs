//! Mobilize is an attack trigger composed from token creation and delayed sacrifice.
use crate::{AbilityKind, AbilitySpec, EffectSpec};

pub(crate) fn schedule_plan(spec: &AbilitySpec) -> Option<crate::compiler_schedule::ScheduledPlan> {
    if spec.kind != AbilityKind::Triggered || !spec.targets.is_empty() || spec.duration.is_some() {
        return None;
    }
    let [EffectSpec::AttackingTokenBatchWithDelayedSacrifice { count, token }] =
        spec.effects.as_slice()
    else {
        return None;
    };
    if token.entry_mode != crate::TokenEntryMode::TappedAttacking {
        return None;
    }
    Some(crate::compiler_schedule::ScheduledPlan::new(
        vizier_content_magic::mobilize_program::program(i64::from(*count)),
        crate::compiler_schedule::DelayedTiming::Boundary(vizier_rules::ScheduleBoundaryKind::any(
            vizier_rules::ScheduleStep::End,
        )),
        crate::compiler_schedule::ScheduledAction::SacrificeCapturedObjectSet,
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    fn source(text: &str) -> String {
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000a181", "name":"Generic Muster Subject", "layout":"normal", "type_line":"Creature", "oracle_text":text, "power":"2", "toughness":"3", "keywords": if text.contains("Flying") { vec!["Mobilize", "Flying"] } else { vec!["Mobilize"] }}).to_string()
    }

    pub(crate) fn mobilize_compiles_parameterized_attacking_token_batches() {
        let ruleset = crate::default_ruleset().unwrap();
        for count in [0, 1, 2, 3, 12] {
            let compiled =
                crate::compile_oracle_fixture(&source(&format!("Mobilize {count}")), &ruleset)
                    .expect("parameterized mobilize");
            assert_eq!(compiled.abilities.len(), 2);
            let ability = &compiled.abilities[0];
            assert_eq!(
                ability.program,
                vizier_content_magic::mobilize_program::program(i64::from(count))
            );
            let trigger = ability.spec.trigger.as_ref().unwrap();
            assert_eq!(trigger.event, crate::TriggerEventKind::AttackersDeclared);
            assert_eq!(trigger.subject, crate::TriggerSubject::Source);
            assert_eq!(
                ability.tokens[0].entry_mode,
                crate::TokenEntryMode::TappedAttacking
            );
        }
    }

    pub(crate) fn mobilize_does_not_rebind_a_delayed_source_sacrifice() {
        let base = crate::default_ruleset().unwrap();
        let card = crate::compile_oracle_fixture(&source("Mobilize 1"), &base).unwrap();
        assert_eq!(card.abilities.len(), 2);
        assert_eq!(
            card.abilities[1].program,
            vizier_content_magic::mobilize_program::sacrifice_program()
        );
        assert!(card.abilities[0].link.is_some());
        assert!(card.abilities[1].link.is_some());
    }

    pub(crate) fn mobilize_renders_decodes_and_round_trips() {
        let base = crate::default_ruleset().unwrap();
        for text in [
            "Mobilize 0",
            "Mobilize 1",
            "Flying\nMobilize 3",
            "Mobilize 2\nFlying",
            "Mobilize 1\nMobilize 2",
        ] {
            let compiled = crate::compile_json_line(&source(text), &base).unwrap();
            let ruleset = crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let catalog = crate::build_catalog(vec![compiled], &ruleset).unwrap();
            crate::catalog_ability_shapes(&catalog).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), text);
            let bytes = crate::compile_cardpack_artifact(&source(text), &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        }
    }
}
