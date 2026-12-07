//! Firebending lowers to an ordinary attack trigger with phase-lived mana.
use crate::{AbilityAst, AbilityZone, EffectSpec, ManaColor, TriggerEffect, TriggerSubject};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, QueryKind, Register, ValueType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManaAmount {
    Constant(u32),
    SourcePower,
    CapturedDamage,
}

pub(crate) fn firebending(amount: ManaAmount) -> (AbilityAst, &'static str, &'static str) {
    let trigger = Box::new(crate::TriggerSpec {
        event: crate::TriggerEventKind::AttackersDeclared,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: crate::SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: crate::TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: TriggerSubject::Source,
        resolution_payment: None,
        resolution_sacrifice: None,
    });
    let ast = AbilityAst::TriggeredEffects {
        trigger,
        active_zones: vec![AbilityZone::Battlefield],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::AddManaUntilEndOfPhase {
                color: ManaColor::Red,
                amount,
            },
        }],
        duration: None,
    };
    (ast, "keyword.firebending", "keyword.firebending")
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::TriggerPlayerChange {
        effect: TriggerEffect::AddManaUntilEndOfPhase { color, amount },
    } = effect
    else {
        return None;
    };
    Some(lower(*color, *amount))
}

pub(super) fn lower(color: ManaColor, quantity: ManaAmount) -> Program {
    let player = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let resource = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    let mut parameters = vec![player];
    let mut capabilities = BTreeSet::from([Capability::CoreAction(ActionKind::ProducePhaseMana)]);
    let mut operations = vec![Operation::ConstInt {
        out: resource,
        value: color as i64,
    }];
    match quantity {
        ManaAmount::Constant(value) => operations.push(Operation::ConstInt {
            out: amount,
            value: i64::from(value),
        }),
        ManaAmount::SourcePower => {
            parameters.push(source);
            capabilities.insert(Capability::StateQuery);
            operations.push(Operation::Query {
                out: amount,
                kind: QueryKind::ObjectPower,
                inputs: vec![source],
            });
        }
        ManaAmount::CapturedDamage => unreachable!("captured damage uses turn-mana lowering"),
    }
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::ProducePhaseMana,
            inputs: vec![player, resource, amount],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters,
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::*;
    pub(crate) fn assert_firebending_contract() {
        fixed_power_repeated_reminder_compile_render_and_roundtrip();
        rejects_near_miss_and_unbound_x();
        renderer_refuses_changed_trigger_query_and_mana_lifetime();
    }

    fn source(text: &str) -> String {
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000fb01","name":"Generic Ember Subject","layout":"normal","type_line":"Creature","oracle_text":text,"power":"3","toughness":"4","keywords":["Firebending"]}).to_string()
    }
    fn fixed_power_repeated_reminder_compile_render_and_roundtrip() {
        let ruleset = default_ruleset().unwrap();
        for text in [
            "Firebending 0",
            "Firebending 12",
            "Firebending 1 (Whenever this creature attacks, add {R}. This mana lasts until end of combat.)",
            "Firebending X, where X is this creature's power.",
            "Firebending 1\nFirebending 2",
        ] {
            let input = source(text);
            let compiled = crate::compile_oracle_fixture(&input, &ruleset).unwrap();
            assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
            let evidence = draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&input, &evidence).unwrap();
            let loaded = load_cardpack(&bytes).unwrap();
            assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
            let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::Standard)
                .render_card(loaded.catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            let actual = rendered.plain_text(&loaded.catalog).unwrap();
            assert_eq!(
                actual.matches("Firebending").count(),
                compiled.abilities.len()
            );
            let keywords = vec!["Firebending".to_owned()];
            assert_eq!(
                normalize_oracle_for_comparison(text, &keywords).unwrap(),
                normalize_oracle_for_comparison(&actual, &keywords).unwrap()
            );
            for ability in &loaded.catalog.abilities {
                assert!(!ability.traits.contains(&AbilityTrait::ManaAbility));
            }
        }
    }
    fn rejects_near_miss_and_unbound_x() {
        let ruleset = default_ruleset().unwrap();
        for text in [
            "Firebending",
            "Firebending -1",
            "Firebending X",
            "Firebending 1 whenever it blocks",
            "Firebending X, where X is this creature's toughness.",
        ] {
            assert!(
                crate::compile_oracle_fixture(&source(text), &ruleset).is_err(),
                "{text}"
            );
        }
    }
    fn renderer_refuses_changed_trigger_query_and_mana_lifetime() {
        let ruleset = default_ruleset().unwrap();
        let card = crate::compile_oracle_fixture(
            &source("Firebending X, where X is this creature's power."),
            &ruleset,
        )
        .unwrap();
        let ruleset = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = build_catalog(vec![card], &ruleset).unwrap();
        for mutation in 0..3 {
            let mut changed = catalog.clone();
            let index =
                usize::try_from(changed.abilities[0].programs.resolution.unwrap().index()).unwrap();
            match mutation {
                0 => changed.abilities[0].trigger.as_mut().unwrap().subject = TriggerSubject::Any,
                1 => {
                    let vizier_rules::Operation::Query { kind, .. } =
                        &mut changed.programs[index].operations[1]
                    else {
                        panic!("power query");
                    };
                    *kind = vizier_rules::QueryKind::ObjectToughness;
                }
                2 => {
                    let vizier_rules::Operation::ApplyAction { kind, .. } =
                        &mut changed.programs[index].operations[2]
                    else {
                        panic!("mana action");
                    };
                    *kind = vizier_rules::ActionKind::AddResource;
                }
                _ => unreachable!(),
            }
            let report = RulesTextRenderer::new(&changed, ReminderPolicy::None)
                .render_card(changed.cards[0].id);
            assert!(!report.is_complete());
        }
    }
}
