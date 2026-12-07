use vizier_content_magic::EffectPrimitive;
use vizier_content_magic::{
    AbilityAst, DamagePreventionAmount, DamagePreventionRider, DamagePreventionSubject,
    DamageSourceSpec, EffectRecipient, EffectSpec, ModeChoiceSpec, ModeSpec, NumberExpr,
    PermanentType, PreventedDamageKind, SpellEffectSpec, TargetSpecPredicate, ZoneMoveDestination,
    ZoneMovePlacement,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;
use crate::content_support::{one_target, positive_i64_operand};

pub(super) fn structured(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    if operation.operation_key == "modal_exile_one_or_both" {
        return exile_one_or_both(operation).map(Some);
    }
    if operation.operation_key != "modal_life_gain_or_prevent_damage" {
        return Ok(None);
    }
    let [amount] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local modal spell requires one positive amount",
        ));
    };
    let amount = positive_i64_operand(amount, "local modal amount")?;
    let life = EffectSpec::Primitive(vizier_content_magic::EffectPrimitive::LifeGain {
        amount: NumberExpr::Constant(amount),
        recipient: EffectRecipient::Target,
    });
    Ok(Some(AbilityAst::SpellEffects(SpellEffectSpec {
        additional_costs: Vec::new(),
        targets: vec![one_target(TargetSpecPredicate::Player)],
        target_count_cost_increase: None,
        mode_choice: Some(ModeChoiceSpec {
            allow_repetition: false,
            extension: vizier_content_magic::ModeChoiceExtension {
                choose_on_resolution: false,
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
            modes: vec![
                ModeSpec {
                    targets: vec![one_target(TargetSpecPredicate::Player)],
                    effects: vec![life.clone()],
                    duration: None,
                },
                ModeSpec {
                    targets: vec![one_target(TargetSpecPredicate::Any)],
                    effects: vec![EffectSpec::Primitive(EffectPrimitive::PreventDamage {
                        amount: DamagePreventionAmount::Next(NumberExpr::Constant(amount)),
                        subject: DamagePreventionSubject::Recipient(EffectRecipient::Target),
                        source: DamageSourceSpec::Any,
                        kind: PreventedDamageKind::Any,
                        rider: DamagePreventionRider::None,
                    })],
                    duration: None,
                },
            ],
        }),
        resolution_sacrifice: None,
        resolution_object_choice: None,
        resolution_payment: None,
        effects: vec![life],
        duration: None,
        casting_restriction: None,
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
    })))
}

fn exile_one_or_both(operation: &proto::TypedOperation) -> Result<AbilityAst, ComplianceError> {
    let [first, second] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "two exile mode card types required",
        ));
    };
    let parse_type = |value: &proto::Value| match value.kind.as_ref() {
        Some(proto::value::Kind::CardType(value)) => match value.as_str() {
            "artifact" => Ok(PermanentType::Artifact),
            "creature" => Ok(PermanentType::Creature),
            "enchantment" => Ok(PermanentType::Enchantment),
            "land" => Ok(PermanentType::Land),
            _ => Err(ComplianceError::invalid("unsupported exile mode card type")),
        },
        _ => Err(ComplianceError::invalid("exile mode requires a card type")),
    };
    let modes = [parse_type(first)?, parse_type(second)?]
        .into_iter()
        .map(|card_type| ModeSpec {
            targets: vec![one_target(TargetSpecPredicate::PermanentTypes(vec![
                card_type,
            ]))],
            effects: vec![EffectSpec::Primitive(
                vizier_content_magic::EffectPrimitive::MoveTarget(
                    ZoneMoveDestination::SharedRegion {
                        region: vizier_content_magic::RegionKind::Exile,
                        placement: ZoneMovePlacement::Top,
                    }
                    .into(),
                ),
            )],
            duration: None,
        })
        .collect::<Vec<_>>();
    let first = &modes[0];
    Ok(AbilityAst::SpellEffects(SpellEffectSpec {
        additional_costs: Vec::new(),
        targets: first.targets.clone(),
        target_count_cost_increase: None,
        mode_choice: Some(ModeChoiceSpec {
            allow_repetition: false,
            extension: vizier_content_magic::ModeChoiceExtension {
                choose_on_resolution: false,
                commander_both: false,
                spree_costs: Vec::new(),
                awaken: None,
                cleave: None,
                overload: None,
                escalate: None,
                entwine: None,
            },
            minimum: 1,
            maximum: 2,
            modes: modes.clone(),
        }),
        resolution_sacrifice: None,
        resolution_object_choice: None,
        resolution_payment: None,
        effects: first.effects.clone(),
        duration: None,
        casting_restriction: None,
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
    }))
}
