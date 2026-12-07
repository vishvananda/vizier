//! Mobilize is an attack trigger composed from token creation and delayed sacrifice.
use crate::{
    AbilityAst, AbilityKind, AbilitySpec, EffectSpec, TriggerControllerScope, TriggerSubject,
};

pub(crate) fn mobilize(count: u16) -> Option<(AbilityAst, &'static str, &'static str)> {
    if count > vizier_rules::MAXIMUM_BOUNDED_ITEMS {
        return None;
    }
    let mut token = crate::compiler_token::creature_token(
        "Warrior Token",
        vec![crate::ManaColor::Red],
        &["Warrior"],
        1,
        1,
    );
    token.entry_mode = crate::TokenEntryMode::TappedAttacking;
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::End,
        TriggerControllerScope::SourceController,
        crate::SourceTapCondition::Any,
    );
    trigger.event = crate::TriggerEventKind::AttackersDeclared;
    trigger.step = None;
    trigger.subject = TriggerSubject::Source;
    Some((
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::AttackingTokenBatchWithDelayedSacrifice { count, token }],
        ),
        "trigger.attacking_token_batch_delayed_sacrifice",
        "trigger.attacking_token_batch_delayed_sacrifice",
    ))
}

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
    use super::*;

    fn source(text: &str) -> String {
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000a181", "name":"Generic Muster Subject", "layout":"normal", "type_line":"Creature", "oracle_text":text, "power":"2", "toughness":"3", "keywords": if text.contains("Flying") { vec!["Mobilize", "Flying"] } else { vec!["Mobilize"] }}).to_string()
    }

    pub(crate) fn mobilize_compiles_parameterized_attacking_token_batches() {
        let ruleset = crate::default_ruleset().unwrap();
        for count in [0, 1, 2, 3, 12] {
            let compiled =
                crate::compile_oracle_fixture(&source(&format!("Mobilize {count}")), &ruleset)
                    .expect("parameterized mobilize");
            let ast = &compiled.abilities[0].ast;
            let AbilityAst::TriggeredEffects {
                trigger, effects, ..
            } = ast
            else {
                panic!("trigger");
            };
            assert_eq!(trigger.event, crate::TriggerEventKind::AttackersDeclared);
            assert_eq!(trigger.subject, TriggerSubject::Source);
            assert!(
                matches!(&effects[0], EffectSpec::AttackingTokenBatchWithDelayedSacrifice { count: value, token } if *value == count && token.entry_mode == crate::TokenEntryMode::TappedAttacking)
            );
        }
    }

    pub(crate) fn mobilize_does_not_rebind_a_delayed_source_sacrifice() {
        let base = crate::default_ruleset().unwrap();
        let card = crate::compile_json_line(&source("Mobilize 1"), &base).unwrap();
        let mut spec = card.abilities[0].spec.clone();
        let [EffectSpec::AttackingTokenBatchWithDelayedSacrifice { count, token }] =
            spec.effects.as_slice()
        else {
            panic!("mobilize");
        };
        spec.effects = vec![
            EffectSpec::CreateToken {
                count: crate::ResolutionNumberExpression::Constant(i64::from(*count)),
                token: token.clone(),
            },
            EffectSpec::ScheduleEffect {
                unless_paid: None,
                boundary: vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
                effect: crate::ScheduledPayload::Resolve(Box::new(
                    EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice,
                )),
            },
        ];
        assert!(schedule_plan(&spec).is_none());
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
            let ability = catalog
                .abilities
                .iter()
                .find(|ability| vizier_content_magic::mobilize_count(&catalog, ability).is_some())
                .unwrap();
            let mut corrupt = ability.clone();
            corrupt.trigger.as_mut().unwrap().subject = TriggerSubject::Any;
            assert!(vizier_content_magic::mobilize_count(&catalog, &corrupt).is_none());
            let mut corrupt_catalog = catalog.clone();
            let linked = catalog.linked_ability_pair(ability.id).unwrap();
            corrupt_catalog
                .abilities
                .iter_mut()
                .find(|item| item.id == linked)
                .unwrap()
                .trigger
                .as_mut()
                .unwrap()
                .step = Some(crate::TriggerStep::Upkeep);
            assert!(vizier_content_magic::mobilize_count(&corrupt_catalog, ability).is_none());
            let mut corrupt_catalog = catalog.clone();
            corrupt_catalog.tokens[0].name = catalog.faces[0].name;
            assert!(vizier_content_magic::mobilize_count(&corrupt_catalog, ability).is_none());
            let mut corrupt_catalog = catalog.clone();
            corrupt_catalog.tokens[0].toughness = Some(crate::NumberExpr::Constant(2));
            assert!(vizier_content_magic::mobilize_count(&corrupt_catalog, ability).is_none());
        }
    }
}
