//! An Aura's upkeep trigger creates a 1/1 copy of its attached creature.
#[cfg(test)]
use crate::compiler_copy_token::{CopyTokenException, CopyTokenSpec};
#[cfg(test)]
use crate::{
    AbilityAst, EffectPrimitive, EffectRecipient, EffectSpec, SourceTapCondition,
    TriggerControllerScope, TriggerStep,
};

#[cfg(test)]
pub(crate) fn copy_with_base_stats(
    power: i64,
    toughness: i64,
) -> (AbilityAst, &'static str, &'static str) {
    let trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::Primitive(EffectPrimitive::Copy {
                subject: EffectRecipient::AttachedObject,
                copy: CopyTokenSpec {
                    token: copy_token(power, toughness),
                    exception: CopyTokenException::BaseStats { power, toughness },
                },
            })],
        ),
        "trigger.attached_creature_upkeep_copy_token",
        "trigger.attached_upkeep_copy_token",
    )
}

#[cfg(test)]
fn copy_token(power: i64, toughness: i64) -> crate::TokenSpec {
    crate::TokenSpec {
        power,
        toughness,
        loyalty: None,
        ..crate::compiler_token_copy::creature_copy_token()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::AbilitySpec;
    use vizier_rules::{ActionKind, Operation, QueryKind};

    pub(crate) fn upkeep_copy_queries_the_enchanted_creature_and_sets_base_stats() {
        let (ast, _, _) = copy_with_base_stats(1, 1);
        let spec = AbilitySpec::from_ast(&ast);
        let program = crate::compiler_copy_token::lower(&spec).expect("copy program");
        assert!(
            program
                .required_capabilities
                .contains(&vizier_rules::Capability::StateQuery)
        );
        assert!(matches!(
            program.operations.as_slice(),
            [
                Operation::Query {
                    kind: QueryKind::AttachedObject,
                    ..
                },
                Operation::ConstInt { value: 1, .. },
                Operation::ConstInt { value: 1, .. },
                Operation::ApplyAction {
                    kind: ActionKind::Copy,
                    ..
                },
                Operation::Return,
            ]
        ));
        let alternate = "Enchant creature you control\nAt the beginning of your upkeep, create a token that's a copy of enchanted creature, except the token is 2/3.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000936", "name": "Generic Upkeep Copy Aura",
            "layout": "normal", "type_line": "Enchantment — Aura", "oracle_text": alternate,
        })
        .to_string();
        let compiled =
            crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap()).unwrap();
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let artifact = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let catalog = crate::load_cardpack(&artifact).unwrap().catalog;
        assert_eq!(
            crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
                .plain_text(&catalog)
                .unwrap(),
            alternate
        );
    }

    pub(crate) fn endless_evil_oracle_compiles_and_renders_both_triggers() {
        let oracle_text = "Enchant creature you control\nAt the beginning of your upkeep, create a token that's a copy of enchanted creature, except the token is 1/1.\nWhen enchanted creature dies, if that creature was a Horror, return this card to its owner's hand.";
        let source = serde_json::json!({
            "oracle_id": "05157e8e-4c8c-455e-a5a1-de8271951c51",
            "name": "Endless Evil",
            "layout": "normal",
            "mana_cost": "{2}{U}",
            "type_line": "Enchantment — Aura",
            "oracle_text": oracle_text,
            "keywords": ["Enchant"],
        })
        .to_string();
        let compiled =
            crate::compile_oracle_fixture(&source, &crate::default_ruleset().expect("ruleset"))
                .unwrap_or_else(|error| panic!("Endless Evil: {error:#?}"));
        let evidence = crate::draft_evidence(&[compiled]).expect("draft evidence");
        let artifact =
            crate::compile_oracle_fixture_artifact(&source, &evidence).expect("cardpack");
        let catalog = crate::load_cardpack(&artifact)
            .expect("decoded cardpack")
            .catalog;
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rendered text"),
            oracle_text
        );
    }
}
