use crate::{
    AbilityAst, CardTypeChangeMode, EffectDuration, EffectRecipient, EffectSpec, NumberExpr,
    ObjectSetSelector, PermanentType,
};

pub(crate) fn forest_animation(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
    power: i64,
    toughness: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::AnimateObjectSet {
                power: NumberExpr::Constant(power),
                toughness: NumberExpr::Constant(toughness),
                selector: forest_selector(),
                card_types: vec![PermanentType::Creature],
                subtype: None,
                type_change: CardTypeChangeMode::RetainExisting,
            }],
            duration: Some(EffectDuration::UntilEndOfTurn),
        },
        "activated.object_set_animation",
        "continuous.object_set_animation",
    )
}

fn forest_selector() -> ObjectSetSelector {
    ObjectSetSelector {
        color: None,
        color_negated: false,
        region: vizier_rules::RegionKind::Battlefield,
        region_owner: None,
        permanent_types: vec![PermanentType::Land],
        controller: Some(EffectRecipient::AbilityController),
        owner: None,
        required_subtypes: vec!["Forest".to_owned()],
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tapped: None,
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
    }
}
