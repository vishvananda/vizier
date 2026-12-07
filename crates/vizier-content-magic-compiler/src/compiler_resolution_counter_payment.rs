#[cfg(test)]
use crate::ResolutionNumberExpression;
use crate::{
    AbilityAst, EffectSpec, ResolutionPaymentCostSpec, ResolutionPaymentOutcome,
    ResolutionPaymentSpec, SourceTapCondition, TriggerPlayer,
};

pub(crate) fn pay_for_effect(
    step: crate::TriggerStep,
    scope: crate::TriggerControllerScope,
    cost: ResolutionPaymentCostSpec,
    effect: EffectSpec,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let mut ast =
        crate::ability_spec::step_trigger_ast(step, scope, SourceTapCondition::Any, effect);
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    trigger.resolution_payment = Some(ResolutionPaymentSpec {
        cost,
        payer: TriggerPlayer::AbilityController,
        effect_on: ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    Some((
        ast,
        "trigger.optional_source_counter_payment",
        "resolution.resource_payment",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    const SOURCE: &str = include_str!("../../../fixtures/cards/counter-payment-quantity.jsonl");

    #[test]
    fn counter_payment_quantity_compiles_round_trips_and_renders() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let card = crate::compile_oracle_fixture(SOURCE, &ruleset).expect("quantity source");
        let evidence = crate::draft_evidence(&[card]).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(SOURCE, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&bytes).expect("pack");
        assert_eq!(crate::encode_cardpack(&pack).expect("round trip"), bytes);
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert_eq!(
            report.plain_text(&pack.catalog).expect("render"),
            "This artifact enters with three +1/+1 counters on it.\nAt the beginning of your upkeep, you may remove any number of +1/+1 counters from this artifact. If you do, create that many 1/1 colorless Insect artifact creature tokens. They each have flying and \"This token can't be enchanted.\""
        );
        let index = pack
            .catalog
            .abilities
            .iter()
            .position(|ability| ability.resolution_number_choice.is_some())
            .expect("quantity ability");
        let ability = &pack.catalog.abilities[index];
        assert_eq!(
            ability
                .resolution_number_choice
                .as_ref()
                .expect("choice")
                .maximum,
            ResolutionNumberExpression::SourceCounterCount {
                counter: crate::CounterKind::PlusOnePlusOne
            }
        );
        let mut invalid = pack.catalog.clone();
        invalid.abilities[index]
            .resolution_number_choice
            .as_mut()
            .expect("choice")
            .variable = 9;
        assert!(crate::validate::catalog_ability_shapes(&invalid).is_err());
        let mut invalid = pack.catalog.clone();
        invalid.abilities[index]
            .resolution_number_choice
            .as_mut()
            .expect("choice")
            .maximum = ResolutionNumberExpression::SourceCounterCount {
            counter: crate::CounterKind::Vitality,
        };
        assert!(crate::validate::catalog_ability_shapes(&invalid).is_err());
    }
}
