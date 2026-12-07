use vizier_content_magic::{
    AbilityAst, ActivationSpec, EffectDuration, EffectRecipient, EffectSpec, GrantedKeyword,
    ModeChoiceSpec, ModeSpec, NumberExpr,
};

use super::{ComplianceError, integer_operand, proto, rule_key_operand};

pub(super) fn ast(
    mana_cost: vizier_content_magic::ManaCostExpr,
    taps_source: bool,
    power: &proto::Value,
    toughness: &proto::Value,
    keywords: &[proto::Value],
) -> Result<AbilityAst, ComplianceError> {
    let power = integer_operand(power)?;
    let toughness = integer_operand(toughness)?;
    let keywords = keywords
        .iter()
        .map(|keyword| match rule_key_operand(keyword) {
            Some("banding") => Ok(GrantedKeyword::Banding),
            Some("flying") => Ok(GrantedKeyword::Flying),
            Some("first_strike") => Ok(GrantedKeyword::FirstStrike),
            Some("trample") => Ok(GrantedKeyword::Trample),
            _ => Err(ComplianceError::unsupported(
                "local activated keyword choice is outside the implemented vocabulary",
            )),
        })
        .collect::<Result<Vec<_>, _>>()?;
    if keywords.len() < 2 {
        return Err(ComplianceError::invalid(
            "local activated keyword choice requires at least two modes",
        ));
    }
    let modes = keywords
        .into_iter()
        .map(|keyword| ModeSpec {
            targets: Vec::new(),
            effects: vec![
                EffectSpec::Pump {
                    power: NumberExpr::Constant(power),
                    toughness: NumberExpr::Constant(toughness),
                    recipient: EffectRecipient::Source,
                },
                EffectSpec::GrantKeyword {
                    keyword,
                    recipient: EffectRecipient::Source,
                },
            ],
            duration: Some(EffectDuration::UntilEndOfTurn),
        })
        .collect::<Vec<_>>();
    let effects = modes[0].effects.clone();
    Ok(AbilityAst::ActivatedEffects {
        activation: ActivationSpec {
            loyalty_cost: None,
            mana_cost: Some(mana_cost),
            dynamic_mana_cost: None,
            variable_mana_cost_counter: None,
            taps_source,
            untaps_source: false,
            active_zones: None,
            source_disposition: vizier_content_magic::ActivationSourceDisposition::None,
            source_counter_cost: None,
            mana_ability: false,
            notes_mana_kind_slot: None,
            mana_kind_choices: Vec::new(),
            mana_spend_restrictions: Vec::new(),
            timing: vizier_content_magic::ActivationTiming::Any,
            conditions: Vec::new(),
            graveyard_subtype: None,
            tracking: vizier_content_magic::ActivationTracking::None,
            authority: vizier_content_magic::ActivationAuthority::Controller,
            resolution_payment: None,
            resolution_object_choice: None,
            resolution_objects: Vec::new(),
        },
        additional_costs: Vec::new(),
        targets: Vec::new(),
        mode_choice: Some(ModeChoiceSpec {
            allow_repetition: false,
            extension: vizier_content_magic::ModeChoiceExtension {
                choose_on_resolution: true,
                commander_both: false,
                spree_costs: Vec::new(),
                awaken: None,
                cleave: None,
                overload: None,
                escalate: None,
                entwine: None,
            },
            minimum: 1,
            maximum: 1,
            modes,
        }),
        effects,
        duration: Some(EffectDuration::UntilEndOfTurn),
    })
}
