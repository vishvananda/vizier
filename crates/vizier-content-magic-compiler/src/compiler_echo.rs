//! Echo is a conditional upkeep trigger with a printed payment cost.

use crate::{
    AbilityAst, EffectSpec, ResolutionPaymentCostSpec, ResolutionPaymentOutcome,
    ResolutionPaymentRepetition, ResolutionPaymentSpec, SourceTapCondition, TriggerConditionSpec,
    TriggerControllerScope, TriggerPlayer, TriggerStep,
};

pub(crate) fn sacrifice_two_lands() -> ResolutionPaymentCostSpec {
    ResolutionPaymentCostSpec::MoveSelectedPermanents {
        mandatory: false,
        destination: crate::AbilityZone::Graveyard,
        selection: crate::ability_spec::ResolutionPermanentSelectionSpec {
            permanent_types: vec![crate::PermanentType::Land],
            required_subtypes: Vec::new(),
            color: None,
            tapped: None,
            excluded_keywords: Vec::new(),
            controller: Some(TriggerPlayer::AbilityController),
            creator: None,
        },
        quantity_variable: 0,
        minimum: 2,
        maximum: 2,
        exact_source_counter: None,
    }
}

pub(super) fn echo(cost: ResolutionPaymentCostSpec) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.intervening_condition = Some(TriggerConditionSpec::SourceControlledSincePreviousUpkeep);
    trigger.resolution_payment = Some(ResolutionPaymentSpec {
        cost,
        payer: TriggerPlayer::AbilityController,
        effect_on: ResolutionPaymentOutcome::Declined,
        repetition: ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice],
        ),
        "keyword.echo",
        "echo.pay_or_sacrifice",
    )
}

pub(super) fn validate_source_keyword(
    card: &crate::source::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if card
        .keywords
        .iter()
        .any(|keyword| keyword.eq_ignore_ascii_case("Echo"))
        && !abilities
            .iter()
            .any(|ability| ability.mechanic_id == "echo.pay_or_sacrifice")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 4,
            detail: "Echo requires a printed cost and upkeep trigger".to_owned(),
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{ReminderPolicy, RulesTextRenderer, compile_json_line, default_ruleset};

    pub(crate) fn compiles_and_renders_echo_from_typed_trigger() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000e301","name":"Generic Echo Red Creature","layout":"normal","mana_cost":"{1}{R}","type_line":"Creature — Elemental","oracle_text":"Echo {R}","power":"2","toughness":"2","keywords":["Echo"]}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let card = compile_json_line(source, &ruleset).expect("echo card");
        assert!(card.abilities.iter().any(|ability| {
            ability.mechanic_id == "echo.pay_or_sacrifice"
                && ability.spec.trigger.as_ref().is_some_and(|trigger| {
                    trigger.intervening_condition
                        == Some(TriggerConditionSpec::SourceControlledSincePreviousUpkeep)
                })
        }));
        let evidence = crate::draft_evidence(&[card]).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&bytes).expect("round trip");
        assert_eq!(crate::encode_cardpack(&pack).expect("encode"), bytes);
        let rendered = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id)
            .plain_text(&pack.catalog)
            .expect("render");
        assert_eq!(rendered, "Echo {R}");
        for (source, expected) in [
            (
                r#"{"oracle_id":"00000000-0000-4000-8000-00000000e304","name":"Generic Echo Discard Creature","layout":"normal","mana_cost":"{3}","type_line":"Creature — Beast","oracle_text":"Echo—Discard a card.","power":"3","toughness":"2","keywords":["Echo"]}"#,
                "Echo—Discard a card.",
            ),
            (
                r#"{"oracle_id":"00000000-0000-4000-8000-00000000e305","name":"Generic Echo Sacrifice Creature","layout":"normal","mana_cost":"{3}","type_line":"Creature — Beast","oracle_text":"Echo—Sacrifice two lands.","power":"3","toughness":"2","keywords":["Echo"]}"#,
                "Echo—Sacrifice two lands.",
            ),
        ] {
            let card = compile_json_line(source, &ruleset).expect("echo cost variant");
            let evidence = crate::draft_evidence(&[card]).expect("evidence");
            let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("artifact");
            let pack = crate::load_cardpack(&bytes).expect("round trip");
            let rendered = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
                .render_card(pack.catalog.cards[0].id)
                .plain_text(&pack.catalog)
                .expect("render");
            assert_eq!(rendered, expected);
        }
    }
}
