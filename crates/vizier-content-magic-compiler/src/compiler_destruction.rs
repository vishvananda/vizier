//! Destruction grammar shared by spell and activated-ability clauses.
//!
//! One target parser and one "destroy all" parser recognize every destruction
//! shape; spell and activated callers differ only in the contract tags they
//! attach and in which target shapes they admit.

use crate::{
    AbilityAst, CounterPaymentSpec, EffectRecipient, EffectSpec, ManaColor, NumberExpr,
    NumberVariable, PermanentSelector, PermanentType, TargetSpecComparison,
    TargetSpecNumericComparison, TargetSpecNumericValue, TargetSpecObjectRole, TargetSpecPredicate,
    ability_spec::{one, spell_effects},
};

#[path = "compiler_destruction_optional.rs"]
pub(crate) mod optional;
#[path = "compiler_destruction_power.rs"]
mod power;
#[path = "compiler_destruction_surveil.rs"]
mod surveil;

pub(crate) fn destroy_lands_unless_any_player_pays_life(
    life: u16,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            Vec::new(),
            vec![EffectSpec::PaymentProtectedDestruction {
                selection: crate::DestructionPaymentSelection::Set(Box::new(
                    crate::ObjectSetSelector {
                        color: None,
                        color_negated: false,
                        region: vizier_rules::RegionKind::Battlefield,
                        region_owner: None,
                        permanent_types: vec![PermanentType::Land],
                        controller: None,
                        owner: None,
                        required_subtypes: Vec::new(),
                        excluded_subtypes: Vec::new(),
                        excluded_keywords: Vec::new(),
                        nontoken: false,
                        tap_history: crate::ObjectSetTapHistory::Any,
                        original_expansion: None,
                        exclude_source: false,
                        tapped: None,
                    },
                )),
                regeneration_allowed: true,
                payer: crate::DestructionPaymentPayer::AnyPlayer,
                mana: 0,
                life,
            }],
            None,
        ),
        "spell.destroy_lands_unless_any_player_pays_life",
        "zone.destroy_lands_unless_any_player_pays_life",
    )
}

pub(super) fn spell_object_set(
    color: Option<ManaColor>,
    required_subtypes: Vec<String>,
    regeneration_allowed: bool,
    syntax: &'static str,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            Vec::new(),
            vec![EffectSpec::DestroyObjectSet {
                method: crate::ObjectSetDestruction::Immediate,
                selector: crate::ObjectSetSelector {
                    color: color.map(crate::PermanentSetColor::Constant),
                    color_negated: false,
                    region: vizier_rules::RegionKind::Battlefield,
                    region_owner: None,
                    permanent_types: Vec::new(),
                    controller: None,
                    owner: None,
                    required_subtypes,
                    excluded_subtypes: Vec::new(),
                    excluded_keywords: Vec::new(),
                    nontoken: false,
                    tap_history: crate::ObjectSetTapHistory::Any,
                    original_expansion: None,
                    exclude_source: false,
                    tapped: None,
                },
                conditions: Vec::new(),
                regeneration_allowed,
            }],
            None,
        ),
        syntax,
        if regeneration_allowed {
            "zone.destroy"
        } else {
            "zone.destroy_all_without_regeneration"
        },
    )
}

pub(crate) fn spell_all(
    selector: PermanentSelector,
    regeneration_allowed: bool,
) -> (AbilityAst, &'static str, &'static str) {
    let syntax = match (&selector, regeneration_allowed) {
        (_, false) => "spell.destroy_all_without_regeneration",
        (PermanentSelector::BasicLandTypes(_), true) => "spell.destroy_all_basic_land_type",
        (_, true) => "spell.destroy_all_permanent_type",
    };
    let mechanic = if regeneration_allowed {
        "zone.destroy"
    } else {
        "zone.destroy_all_without_regeneration"
    };
    (
        destroy_all(selector, regeneration_allowed),
        syntax,
        mechanic,
    )
}

pub(crate) fn spell_target(
    predicate: TargetSpecPredicate,
    regeneration_allowed: bool,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let (syntax, mechanic) = spell_target_contract(&predicate, regeneration_allowed)?;
    Some((
        destroy_target(predicate, regeneration_allowed),
        syntax,
        mechanic,
    ))
}

fn spell_target_contract(
    predicate: &TargetSpecPredicate,
    regeneration_allowed: bool,
) -> Option<(&'static str, &'static str)> {
    let syntax = match (predicate, regeneration_allowed) {
        (predicate, _) if power::is_power_target(predicate) => "spell.destroy_target_power",
        (
            TargetSpecPredicate::Permanent
            | TargetSpecPredicate::CreatureOrPlaneswalker
            | TargetSpecPredicate::PermanentTypes(_)
            | TargetSpecPredicate::OpponentPermanentTypes(_),
            true,
        ) => "spell.destroy_target_permanent_type",
        (
            TargetSpecPredicate::Permanent
            | TargetSpecPredicate::CreatureOrPlaneswalker
            | TargetSpecPredicate::PermanentTypes(_)
            | TargetSpecPredicate::OpponentPermanentTypes(_),
            false,
        ) => "spell.destroy_target_permanent_type_without_regeneration",
        (
            TargetSpecPredicate::PermanentSubtype(_) | TargetSpecPredicate::PermanentSubtypes(_),
            true,
        ) => "spell.destroy_target_subtype",
        (
            TargetSpecPredicate::PermanentSubtype(_) | TargetSpecPredicate::PermanentSubtypes(_),
            false,
        ) => "spell.destroy_target_subtype_without_regeneration",
        (TargetSpecPredicate::PermanentCharacteristics { .. }, true) => {
            "spell.destroy_target_constrained"
        }
        (TargetSpecPredicate::PermanentCharacteristics { .. }, false) => {
            "spell.destroy_target_constrained_without_regeneration"
        }
        (TargetSpecPredicate::PermanentColor(_), true) => "spell.destroy_target_color",
        (TargetSpecPredicate::PermanentColor(_), false) => {
            "spell.destroy_target_color_without_regeneration"
        }
        (TargetSpecPredicate::TappedCreature, true) => "spell.destroy_target_tapped_creature",
        (TargetSpecPredicate::TappedCreature, false) => {
            "spell.destroy_target_tapped_creature_without_regeneration"
        }
        // Specialized creature predicates need their own spell contracts.
        _ => return None,
    };
    let mechanic = if regeneration_allowed {
        "zone.destroy"
    } else {
        "zone.destroy_without_regeneration"
    };
    Some((syntax, mechanic))
}

pub(crate) fn destroy_unless_controller_pays_toughness() -> (AbilityAst, &'static str, &'static str)
{
    (
        spell_effects(
            vec![one(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature,
            ]))],
            vec![EffectSpec::CounterTargetUnlessControllerPays(
                CounterPaymentSpec::target_toughness(),
            )],
            None,
        ),
        "spell.destroy_unless_controller_pays_toughness",
        "zone.destroy_unless_life_toughness",
    )
}

pub(crate) fn destroy_announced_targets(
    targets: Vec<crate::TargetSpec>,
    regeneration_allowed: bool,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            targets,
            vec![EffectSpec::DestroyObject {
                recipient: EffectRecipient::AnnouncedTargets,
                regeneration_allowed,
            }],
            None,
        ),
        "spell.destroy_announced_targets",
        "zone.destroy",
    )
}

/// Contract tags for an activated "Destroy target ..." effect.
pub(crate) fn activated_contract(regeneration_allowed: bool) -> (&'static str, &'static str) {
    if regeneration_allowed {
        ("activated.destroy_target", "zone.destroy")
    } else {
        (
            "activated.destroy_target_without_regeneration",
            "zone.destroy_without_regeneration",
        )
    }
}

pub(crate) fn destroy_land_payment(
    land_type: crate::BasicLandType,
    damage: u16,
    payment: u32,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            Vec::new(),
            vec![EffectSpec::ResolveLandDestructionPayment {
                selector: PermanentSelector::BasicLandTypes(vec![land_type]),
                regeneration_allowed: true,
                damage,
                payment,
            }],
            None,
        ),
        "spell.destroy_all_then_damage_controllers_unless_paid",
        "zone.destroy_all_then_damage_controllers_unless_paid",
    )
}

pub(crate) fn destroy_mana_value_x_then_damage(
    target_type: PermanentType,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![one(TargetSpecPredicate::ObjectNumericComparison(
                TargetSpecNumericComparison {
                    role: TargetSpecObjectRole::Permanent,
                    required_types: vec![target_type],
                    value: TargetSpecNumericValue::ManaValue,
                    comparison: TargetSpecComparison::Equal,
                    operand: NumberExpr::Variable(NumberVariable::ChosenX),
                },
            ))],
            vec![
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Target,
                    regeneration_allowed: false,
                },
                EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                    kind: (),
                    amount: NumberExpr::Variable(NumberVariable::ChosenX),
                    recipient: EffectRecipient::TargetController,
                }),
            ],
            None,
        ),
        "spell.destroy_target_numeric_then_damage_controller",
        "zone.destroy_then_damage_target_controller",
    )
}

#[derive(Clone, Copy)]
pub(crate) enum DestructionValueRider {
    Life,
    Damage,
}

pub(crate) fn destroy_then_controller_loss(
    target: TargetSpecPredicate,
    regeneration_allowed: bool,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![one(target)],
            vec![
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Target,
                    regeneration_allowed,
                },
                EffectSpec::LoseLife {
                    amount: NumberExpr::Constant(amount),
                    recipient: EffectRecipient::TargetController,
                },
            ],
            None,
        ),
        "spell.destroy_then_target_controller_loss",
        "zone.destroy_then_target_controller_loss",
    )
}

pub(crate) fn destroy_then_gain_life(
    target: TargetSpecPredicate,
    regeneration_allowed: bool,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![one(target)],
            vec![
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Target,
                    regeneration_allowed,
                },
                EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                    amount: NumberExpr::Constant(amount),
                    recipient: EffectRecipient::AbilityController,
                }),
            ],
            None,
        ),
        "spell.destroy_then_gain_life",
        "zone.destroy_then_gain_life",
    )
}

pub(crate) fn destroy_then_mana_value(
    target: TargetSpecPredicate,
    rider: DestructionValueRider,
) -> (AbilityAst, &'static str, &'static str) {
    let (proposal, syntax, mechanic) = match rider {
        DestructionValueRider::Life => (
            crate::ProposalKind::LifeChange,
            "spell.destroy_then_target_controller_life",
            "zone.destroy_then_mana_value_life",
        ),
        DestructionValueRider::Damage => (
            crate::ProposalKind::Damage,
            "spell.destroy_then_damage_target_controller_by_mana_value",
            "zone.destroy_then_damage_target_controller_mana_value",
        ),
    };
    (
        spell_effects(
            vec![one(target)],
            vec![
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Target,
                    regeneration_allowed: false,
                },
                EffectSpec::ObjectValueChange {
                    object: EffectRecipient::Target,
                    player: EffectRecipient::TargetController,
                    value: crate::ObjectNumericValue::ManaValue,
                    proposal,
                    divisor: 1,
                },
            ],
            None,
        ),
        syntax,
        mechanic,
    )
}

pub(super) fn lower_effects(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    if let [
        EffectSpec::DestroyObject {
            recipient: EffectRecipient::AnnouncedTargets,
            regeneration_allowed,
        },
    ] = spec.effects.as_slice()
    {
        let maximum = u16::try_from(spec.targets.len()).ok()?;
        if spec.kind != crate::AbilityKind::Spell
            || !(2..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(&maximum)
            || spec.targets.iter().any(|target| target.maximum != 1)
        {
            return None;
        }
        return Some(crate::compiler_effects::announced_target_destruction(
            maximum,
            *regeneration_allowed,
        ));
    }
    if let Some(program) = surveil::lower_effects(spec) {
        return Some(program);
    }
    if let Some(program) = optional::lower(spec) {
        return Some(program);
    }
    if spec.kind == crate::AbilityKind::Spell
        && spec.targets.len() == 1
        && matches!(
            spec.effects.as_slice(),
            [
                EffectSpec::DestroyObject { recipient: EffectRecipient::Target, .. },
                EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                    amount: NumberExpr::Constant(amount),
                    recipient: EffectRecipient::AbilityController,
                }),
            ] if *amount > 0
        )
    {
        return crate::compiler_program_sequence::sequence_effects(spec);
    }
    let target_count = u32::try_from(spec.targets.len()).ok()?;
    if spec.kind != crate::AbilityKind::Spell
        || !(2..=u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(&target_count)
        || spec.effects.len() != spec.targets.len()
        || spec
            .targets
            .iter()
            .any(|target| target.minimum != 1 || target.maximum != 1 || !target.distinct)
    {
        return None;
    }
    let mut regeneration = None;
    for effect in &spec.effects {
        let EffectSpec::DestroyObject {
            recipient: EffectRecipient::Target,
            regeneration_allowed,
        } = effect
        else {
            return None;
        };
        if regeneration.is_some_and(|shared| shared != *regeneration_allowed) {
            return None;
        }
        regeneration = Some(*regeneration_allowed);
    }
    Some(crate::compiler_effects::multi_targeted_destruction(
        target_count,
        regeneration?,
    ))
}

#[cfg(test)]
#[path = "compiler_destruction_creature_or_planeswalker_tests.rs"]
mod creature_or_planeswalker_tests;

#[cfg(test)]
#[path = "compiler_destruction_creature_tests.rs"]
mod creature_tests;

#[cfg(test)]
#[path = "compiler_destruction_tapped_tests.rs"]
mod tapped_tests;

#[cfg(test)]
#[path = "compiler_destruction_tests.rs"]
mod tests;

fn destroy_target(predicate: TargetSpecPredicate, regeneration_allowed: bool) -> AbilityAst {
    spell_effects(
        vec![one(predicate)],
        vec![EffectSpec::DestroyObject {
            recipient: EffectRecipient::Target,
            regeneration_allowed,
        }],
        None,
    )
}

fn destroy_all(selector: PermanentSelector, regeneration_allowed: bool) -> AbilityAst {
    spell_effects(
        Vec::new(),
        vec![EffectSpec::DestroyAll {
            selector,
            regeneration_allowed,
        }],
        None,
    )
}
