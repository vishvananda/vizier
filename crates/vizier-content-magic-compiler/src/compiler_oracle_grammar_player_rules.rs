//! Static player-rule operands supported by Vizier's runtime.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use crate::ability_spec::static_effect_ast;
use crate::{
    EffectSpec, ManaColor, PermanentType, StaticActivatedAbilityFilter,
    StaticActivatedAbilitySelector, StaticActivatedAbilityTargetRelation,
    StaticGenericCostModification, StaticObjectRelation, StaticRuleEffect,
};

use super::{Lowered, aura, color, target_move};

pub(super) fn life_paid_mana(changes: &[ir::Change]) -> Option<Lowered> {
    let [
        ir::Change::PlayerRule(ir::PlayerRule::LifeForManaAction {
            life: ir::Expr::Constant(life),
            mana,
        }),
    ] = changes
    else {
        return None;
    };
    if *life <= 0
        || !matches!(mana.as_ref(), ir::Operand::Vocabulary { family, form }
            if family == "ManaProduceSymbol" && form == "ManaProduceC")
    {
        return None;
    }
    Some(crate::compiler_life_paid_mana::life_paid_colorless(
        u32::try_from(*life).ok()?,
    ))
}

pub(super) fn opponents(changes: &[ir::Change]) -> Option<Lowered> {
    if let [
        ir::Change::PlayerRule(ir::PlayerRule::Prohibit(ir::PlayerAction::CastSpell {
            filter:
                ir::ObjectFilter::Property {
                    property: ir::Property::ManaValue,
                    test:
                        ir::NumberTest::Compare {
                            comparison: ir::Comparison::LessOrEqual,
                            value: ir::Expr::Constant(bound),
                        },
                },
            from: None,
        })),
    ] = changes
    {
        return Some(crate::compiler_spell_prohibition::opponents_bounded(
            u32::try_from(*bound).ok()?,
        ));
    }
    let [
        ir::Change::PlayerRule(ir::PlayerRule::TargetsMustInclude(ir::ObjectFilter::Subtype(
            SubType::Flagbearer,
        ))),
    ] = changes
    else {
        return None;
    };
    Some((
        static_effect_ast(EffectSpec::StaticEffectDiscardMayTopdeck(
            StaticRuleEffect::OpponentsMustChooseFlagbearer,
        )),
        "static.opponents_must_choose_flagbearer",
        "targeting.opponents_choose_flagbearer",
    ))
}

pub(super) fn lower(
    rule: &ir::PlayerRule,
    controller: bool,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    use ir::PlayerRule;
    let (effect, syntax, mechanic) = match rule {
        PlayerRule::SpellCost { spells, modifier } => {
            return spell_cost(spells, modifier, controller);
        }
        PlayerRule::ActivationCost {
            abilities,
            change,
            floor,
        } => {
            return activation_cost(abilities, change, *floor, controller, aura_host);
        }
        PlayerRule::KeywordCost {
            keyword: ir::CostedKeyword::Morph,
            cards: ir::ObjectFilter::Any,
            change: ir::KeywordCostChange::Increase(amount),
            per: None,
            first_each_turn: false,
        } if !controller => (
            EffectSpec::MorphCostIncrease {
                generic: generic_cost(amount)?,
            },
            "static.morph_cost_increase",
            "cost.increase.morph",
        ),
        PlayerRule::GrantKeyword(ir::PlayerKeyword::Hexproof) if controller => (
            EffectSpec::StaticEffectDiscardMayTopdeck(StaticRuleEffect::ControllerHasHexproof),
            "static.controller_has_hexproof",
            "targeting.player_hexproof",
        ),
        PlayerRule::SpendColorAs {
            color,
            as_color: Some(allowed_as),
            others_colorless: false,
            on: ir::ManaPayment::Anything,
        } if controller => (
            EffectSpec::StaticManaSpendAs {
                actual: mana_kind(color)?,
                allowed_as: mana_kind(allowed_as)?,
            },
            "static.mana_spend_as",
            "mana.spend_as_permission",
        ),
        PlayerRule::Prohibit(ir::PlayerAction::GainLife) if !controller => (
            EffectSpec::StaticEffectDiscardMayTopdeck(StaticRuleEffect::PlayersCantGainLife),
            "static.players_cant_gain_life",
            "life.gain_prohibition",
        ),
        PlayerRule::Skip(ir::TurnSection::Draw) if controller => (
            EffectSpec::OmitDrawStep {
                optional: false,
                life_gain: None,
            },
            "replacement.skip_draw_during_draw_step",
            "draw.skip_draw_during_draw_step",
        ),
        PlayerRule::DamageLifeFloor(ir::Expr::Constant(minimum)) if controller && *minimum > 0 => (
            EffectSpec::StaticDamageInterception {
                source: crate::StaticDamageSource::Any,
                recipient: crate::StaticDamageRecipient::Controller,
                condition: crate::StaticDamageCondition::Always,
                outcome: crate::StaticDamageOutcome::ControllerLifeFloor { minimum: *minimum },
            },
            "replacement.damage_controller_life_floor",
            "damage.controller_life_floor",
        ),
        _ => return None,
    };
    Some((static_effect_ast(effect), syntax, mechanic))
}

pub(in crate::compiler::oracle_grammar) fn mana_kind(
    kind: &ir::ManaColor,
) -> Option<crate::ManaKind> {
    Some(match color(kind)? {
        ManaColor::White => crate::ManaKind::White,
        ManaColor::Blue => crate::ManaKind::Blue,
        ManaColor::Black => crate::ManaKind::Black,
        ManaColor::Red => crate::ManaKind::Red,
        ManaColor::Green => crate::ManaKind::Green,
        ManaColor::Colorless => crate::ManaKind::Colorless,
    })
}

fn spell_cost(
    spells: &ir::ObjectFilter,
    modifier: &ir::SpellCostModifier,
    controller: bool,
) -> Option<Lowered> {
    use ir::{ObjectFilter, SpellCostModifier};
    let (effect, syntax, mechanic) = match modifier {
        SpellCostModifier::Reduce {
            reductions,
            spill_into_generic,
        } => {
            // Spillover only affects colored reductions. This arm accepts generic mana.
            let [
                ir::ManaReduction {
                    color: None,
                    amount: ir::Expr::Constant(amount),
                },
            ] = reductions.as_slice()
            else {
                return None;
            };
            let amount = positive(*amount)?;
            match spells {
                ObjectFilter::Any if controller => (
                    EffectSpec::StaticSpellCostIncrease {
                        color: None,
                        modification: StaticGenericCostModification::Reduce {
                            amount,
                            minimum_total_mana: 0,
                        },
                    },
                    "static.spell_cost_reduction",
                    "cost.reduction.spells_you_cast",
                ),
                ObjectFilter::Chosen(ir::ValueKind::CardType)
                    if controller && *spill_into_generic =>
                {
                    (
                        EffectSpec::ChosenCardTypeSpellCostReduction { amount },
                        "static.chosen_card_type_spell_cost_reduction",
                        "cost.reduction.chosen_card_type_spells",
                    )
                }
                ObjectFilter::AnyOf(types)
                    if controller
                        && matches!(
                            types.as_slice(),
                            [
                                ObjectFilter::CardType(CardType::Instant),
                                ObjectFilter::CardType(CardType::Sorcery)
                            ] | [
                                ObjectFilter::CardType(CardType::Sorcery),
                                ObjectFilter::CardType(CardType::Instant)
                            ]
                        ) =>
                {
                    (
                        EffectSpec::InstantSorcerySpellCostReduction { amount },
                        "static.instant_sorcery_spell_cost_reduction",
                        "cost.reduction.instant_sorcery_spells_you_cast",
                    )
                }
                ObjectFilter::TargetsAny(targets) if !controller && targets_source(targets) => (
                    EffectSpec::SpellCostReduction {
                        amount,
                        basis: crate::self_spell_cost_reduction::Basis::TargetsSource,
                    },
                    "static.spell_cost_reduction_targeting_source",
                    "cost.reduction.spells_targeting_source",
                ),
                _ => return None,
            }
        }
        SpellCostModifier::Increase(cost) => {
            let ObjectFilter::Color(spell_color) = spells else {
                return None;
            };
            let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice() else {
                return None;
            };
            let modification = match symbols.as_slice() {
                [ir::ManaSymbol::Generic(amount)] if !controller && *amount > 0 => {
                    StaticGenericCostModification::Increase(*amount)
                }
                [ir::ManaSymbol::Color(mana)] if controller => {
                    StaticGenericCostModification::IncreaseColored {
                        color: ordinary_color(mana)?,
                        amount: 1,
                    }
                }
                _ => return None,
            };
            (
                EffectSpec::StaticSpellCostIncrease {
                    color: Some(ordinary_color(spell_color)?),
                    modification,
                },
                "static.spell_cost_increase",
                "cost.increase.spell_color",
            )
        }
        _ => return None,
    };
    Some((static_effect_ast(effect), syntax, mechanic))
}

fn activation_cost(
    abilities: &ir::ObjectFilter,
    change: &ir::ActivationCostChange,
    floor: Option<i64>,
    controller: bool,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    use ir::{ActivationCostChange, ObjectFilter, ObjectRef, Operand};
    let (selector, modification, mechanic) = match (abilities, change, controller) {
        (ObjectFilter::AbilityOf(filter), ActivationCostChange::Increase(amount), false)
            if floor.is_none() =>
        {
            let (color, permanent_type, object_relation) = match filter.as_ref() {
                ObjectFilter::SameObject(ObjectRef::AttachedTo(holder))
                    if matches!(holder.as_ref(), ObjectRef::Source) =>
                {
                    (
                        None,
                        simple_attachment_type(aura_host?)?,
                        StaticObjectRelation::AttachedToSource,
                    )
                }
                ObjectFilter::AllOf(parts) if parts.len() == 3 => {
                    let kind = parts.iter().find_map(|part| match part {
                        ObjectFilter::CardType(kind) => Some(kind),
                        _ => None,
                    })?;
                    let mana = parts.iter().find_map(|part| match part {
                        ObjectFilter::Color(mana) => Some(mana),
                        _ => None,
                    })?;
                    if !parts.iter().any(|part| {
                        matches!(
                            part,
                            ObjectFilter::InZone(ir::ZoneScope::Shared(ir::EventZone::Battlefield))
                        )
                    }) {
                        return None;
                    }
                    (
                        Some(ordinary_color(mana)?),
                        target_move::permanent_type(kind)?,
                        StaticObjectRelation::Any,
                    )
                }
                _ => return None,
            };
            (
                StaticActivatedAbilitySelector {
                    color,
                    permanent_type,
                    object_relation,
                    target_relation: StaticActivatedAbilityTargetRelation::Any,
                    ability_filter: StaticActivatedAbilityFilter::Any,
                },
                StaticGenericCostModification::Increase(generic_cost(amount)?),
                "cost.modify.activated_source_characteristics",
            )
        }
        (ObjectFilter::AbilityOf(filter), ActivationCostChange::Reduce(amount), false)
            if matches!(filter.as_ref(),
                ObjectFilter::SameObject(ObjectRef::AttachedTo(holder))
                    if matches!(holder.as_ref(), ObjectRef::Source)) =>
        {
            (
                StaticActivatedAbilitySelector {
                    color: None,
                    permanent_type: simple_attachment_type(aura_host?)?,
                    object_relation: StaticObjectRelation::AttachedToSource,
                    target_relation: StaticActivatedAbilityTargetRelation::Any,
                    ability_filter: StaticActivatedAbilityFilter::Any,
                },
                StaticGenericCostModification::Reduce {
                    amount: generic_reduction(amount)?,
                    minimum_total_mana: u32::try_from(floor?).ok()?,
                },
                "cost.modify.attached_activated_source",
            )
        }
        (ObjectFilter::AllOf(parts), ActivationCostChange::Reduce(amount), true)
            if floor.is_none() =>
        {
            let ([
                ObjectFilter::OnStack(kind),
                ObjectFilter::TargetsAny(targets),
            ]
            | [
                ObjectFilter::TargetsAny(targets),
                ObjectFilter::OnStack(kind),
            ]) = parts.as_slice()
            else {
                return None;
            };
            if !matches!(kind, ir::StackTrait::Keyword(ir::AbilityKeyword::Equip))
                || !targets_source(targets)
            {
                return None;
            }
            let Operand::List(symbols) = amount.as_ref() else {
                return None;
            };
            let [symbol] = symbols.as_slice() else {
                return None;
            };
            (
                StaticActivatedAbilitySelector {
                    color: None,
                    permanent_type: PermanentType::Artifact,
                    object_relation: StaticObjectRelation::Any,
                    target_relation: StaticActivatedAbilityTargetRelation::TargetsSource,
                    ability_filter: StaticActivatedAbilityFilter::Equip,
                },
                StaticGenericCostModification::Reduce {
                    amount: generic_reduction(symbol)?,
                    minimum_total_mana: 0,
                },
                "cost.modify.equip_target_source",
            )
        }
        _ => return None,
    };
    Some((
        static_effect_ast(EffectSpec::StaticActivatedAbilityCostModification {
            selector: crate::ActivatedCostScope::Permanent(selector),
            modification,
        }),
        "static.activated_ability_cost_modification",
        mechanic,
    ))
}

fn simple_attachment_type(host: aura::Host) -> Option<PermanentType> {
    match host {
        aura::Host::Artifact => Some(PermanentType::Artifact),
        aura::Host::Creature => Some(PermanentType::Creature),
        aura::Host::Enchantment => Some(PermanentType::Enchantment),
        aura::Host::Land => Some(PermanentType::Land),
        _ => None,
    }
}

fn targets_source(targets: &ir::Recipients) -> bool {
    matches!(
        targets,
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
    )
}

fn ordinary_color(value: &ir::ManaColor) -> Option<ManaColor> {
    color(value).filter(|value| *value != ManaColor::Colorless)
}

pub(super) fn generic_cost(operand: &ir::Operand) -> Option<u32> {
    generic_cost_amount(operand).filter(|amount| *amount > 0)
}

pub(super) fn generic_cost_amount(operand: &ir::Operand) -> Option<u32> {
    generic_term(operand, "ManaSymbol", "ManaCostGeneric")
}

fn generic_reduction(operand: &ir::Operand) -> Option<u32> {
    generic_term(operand, "CostReductionSymbol", "CostReduceGeneric").filter(|amount| *amount > 0)
}

fn generic_term(operand: &ir::Operand, family_name: &str, form_name: &str) -> Option<u32> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = operand
    else {
        return None;
    };
    let [ir::Operand::Integer(amount)] = operands.as_slice() else {
        return None;
    };
    (family == family_name && form == form_name).then_some(())?;
    u32::try_from(*amount).ok()
}

fn positive(value: i64) -> Option<u32> {
    u32::try_from(value).ok().filter(|value| *value > 0)
}
