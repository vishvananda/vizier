use crate::{
    AbilityAst, AbilityZone, EffectSpec, PermanentType, ResolutionPaymentCostSpec,
    ResolutionPaymentOutcome, ResolutionPaymentSpec, SourceTapCondition, TriggerControllerScope,
    TriggerPlayer, TriggerStep,
};

pub(super) fn upkeep_sacrifice_or_opponent_control(
    count: u16,
    subtype: &str,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.resolution_payment = Some(ResolutionPaymentSpec {
        cost: ResolutionPaymentCostSpec::MoveSelectedPermanents {
            mandatory: true,
            destination: AbilityZone::Graveyard,
            selection: crate::ability_spec::ResolutionPermanentSelectionSpec {
                permanent_types: vec![PermanentType::Land],
                required_subtypes: vec![subtype.to_owned()],
                color: None,
                tapped: None,
                excluded_keywords: Vec::new(),
                controller: Some(TriggerPlayer::AbilityController),
                creator: None,
                object: None,
            },
            quantity_variable: 0,
            minimum: count,
            maximum: count,
            exact_source_counter: None,
        },
        payer: TriggerPlayer::AbilityController,
        effect_on: ResolutionPaymentOutcome::Declined,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    let selector = crate::ObjectSetSelector {
        color: None,
        color_negated: false,
        region: vizier_rules::RegionKind::Battlefield,
        region_owner: None,
        permanent_types: vec![PermanentType::Land],
        controller: Some(crate::EffectRecipient::AbilityController),
        owner: None,
        required_subtypes: vec![subtype.to_owned()],
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tapped: None,
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
    };
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::SacrificeObjectSet {
                selector,
                count: Some(count),
                otherwise: vec![
                    EffectSpec::SetTapped {
                        tapped: true,
                        recipient: crate::EffectRecipient::Source,
                    },
                    EffectSpec::SetController {
                        recipient: crate::EffectRecipient::Target,
                        controller: crate::EffectPlayer::Target,
                    },
                ],
            }],
            duration: None,
        },
        "trigger.upkeep_sacrifice_basic_lands_or_opponent_control",
        "trigger.upkeep_sacrifice_set_or_opponent_control",
    )
}

pub(crate) fn lower_opponent_control(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    let [
        EffectSpec::SacrificeObjectSet {
            selector,
            count: Some(count),
            ..
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let [subtype] = selector.required_subtypes.as_slice() else {
        return None;
    };
    let (
        AbilityAst::TriggeredEffects {
            trigger, effects, ..
        },
        _,
        _,
    ) = upkeep_sacrifice_or_opponent_control(*count, subtype)
    else {
        return None;
    };
    (spec.kind == crate::AbilityKind::Triggered
        && spec.targets.is_empty()
        && spec.active_zones == [AbilityZone::Battlefield]
        && spec.trigger.as_ref() == Some(trigger.as_ref())
        && spec.effects == effects)
        .then(vizier_content_magic::upkeep_opponent_control_program::program)
}
