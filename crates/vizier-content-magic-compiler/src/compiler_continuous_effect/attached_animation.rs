use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, ContributionKind, IR_VERSION, Operation, Program, ProgramKind, Register,
    ValueType,
};

use crate::{
    AbilityKind, AbilitySpec, BasePowerToughnessValue, CardTypeChangeMode, EffectDuration,
    EffectPrimitive, EffectRecipient, EffectSpec, GrantedKeyword, ManaColor, NumberExpr,
    PermanentType,
};

const COLOR_CAPTURE: u16 = 3;
const KEYWORD_CAPTURE: u16 = 4;

struct Animation {
    power: i64,
    toughness: i64,
    color: ManaColor,
    keyword: Option<GrantedKeyword>,
    subtype: String,
}

pub(super) fn contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    let animation = parse(spec)?;
    contributions_for(&animation.subtype, animation.keyword)
}
pub(crate) fn contributions_for(
    subtype: &str,
    keyword: Option<GrantedKeyword>,
) -> Option<Vec<Program>> {
    let mut programs = vec![
        super::captured_power_toughness_contribution_for_recipient(
            ContributionKind::SetBasePowerToughness,
            EffectRecipient::AttachedObject,
        )?,
        super::captured_card_type_contribution(
            EffectRecipient::AttachedObject,
            &[PermanentType::Creature],
            Some(subtype),
            CardTypeChangeMode::RetainExisting,
        )?,
        captured_value_contribution(COLOR_CAPTURE, ContributionKind::SetColor),
    ];
    if keyword.is_some() {
        programs.push(super::captured_keyword_contribution_at(KEYWORD_CAPTURE));
    }
    Some(programs)
}

pub(super) fn resolution(spec: &AbilitySpec) -> Option<Program> {
    let animation = parse(spec)?;
    Some(vizier_content_magic::attached_land_animation::program(
        animation.power,
        animation.toughness,
        animation.color,
        animation.keyword,
    ))
}

fn parse(spec: &AbilitySpec) -> Option<Animation> {
    if spec.kind != AbilityKind::Activated || spec.duration != Some(EffectDuration::UntilEndOfTurn)
    {
        return None;
    }
    let [
        EffectSpec::Primitive(EffectPrimitive::SetBaseCharacteristics {
            value:
                BasePowerToughnessValue::Fixed {
                    power: NumberExpr::Constant(power),
                    toughness: Some(NumberExpr::Constant(toughness)),
                },
            recipient: EffectRecipient::AttachedObject,
        }),
        EffectSpec::ChangeCardTypes {
            recipient: EffectRecipient::AttachedObject,
            card_types,
            subtype: Some(subtype),
            type_change: CardTypeChangeMode::RetainExisting,
        },
        EffectSpec::SetColor(color),
        ..,
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if card_types != &[PermanentType::Creature] {
        return None;
    }
    let keyword = match spec.effects.get(3) {
        Some(EffectSpec::GrantKeyword {
            keyword,
            recipient: EffectRecipient::AttachedObject,
        }) if spec.effects.len() == 4 => Some(*keyword),
        None if spec.effects.len() == 3 => None,
        _ => return None,
    };
    Some(Animation {
        power: *power,
        toughness: *toughness,
        color: *color,
        keyword,
        subtype: subtype.clone(),
    })
}

fn captured_value_contribution(capture_tag: u16, kind: ContributionKind) -> Program {
    let value = Register::new(0, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: crate::compiler_continuous_captures::target_value_effect_captures(capture_tag),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::LoadCapture {
                out: value,
                capture_tag,
            },
            Operation::EmitContribution {
                kind,
                inputs: vec![value],
            },
            Operation::Return,
        ],
    }
}
