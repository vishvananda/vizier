//! Resolution conditions over the source or its controller.

use crate::compiler::oracle_grammar::lowering::conditions::control_count;

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType, SuperType},
};
use vizier_rules::RegionKind;

use crate::{
    AbilityAst, AbilityZone, ActivationSpec, CounterChangeAmount, CounterKind, EffectCondition,
    EffectPrimitive, EffectRecipient, EffectSpec, ObjectDesignation, TargetSpecPredicate,
    ZoneMoveDestination, ZoneMovePlacement, ability_spec::one,
};

use super::super::{
    Lowered, counters, first_target, mass_damage, prevention, single_operation, single_target,
    target_domain, target_move, unannounced,
};
use super::fixed_activation;

#[path = "compiler_oracle_grammar_counter_grant.rs"]
mod counter_grant;
#[path = "compiler_oracle_grammar_activation_optional.rs"]
mod optional;
pub(in crate::compiler::oracle_grammar::lowering) use optional::hand_to_battlefield;

pub(in crate::compiler::oracle_grammar::lowering) fn lower(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if let Some(lowered) = capped_source_counters(cost, limits, announcement, body)
        .or_else(|| counter_grant::lower(cost, limits, announcement, body))
        .or_else(|| super::super::land_types::mark_land(cost, limits, announcement, body))
    {
        return Some(lowered);
    }
    if let [
        ir::Instruction::Optional {
            decider: ir::PlayerRef::AbilityController,
            body,
        },
    ] = body.instructions.as_slice()
    {
        return optional::lower(cost, limits, announcement, body);
    }
    let [
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let activation = fixed_activation(cost, limits)?;
    match condition {
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::Tapped,
        } if otherwise.instructions.is_empty() => tapped_then_exile(activation, announcement, then),
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::State(ir::ObjectState::Suspected),
        } if unannounced(announcement) => suspected(activation, then, otherwise),
        ir::Condition::ObjectMatches {
            object:
                ir::ObjectRef::RecipientObject {
                    slot: ir::TargetSlot(0),
                    index: 0,
                },
            filter: ir::ObjectFilter::AllOf(filters),
        } if green_creature(filters) => {
            conditional_prevention(activation, announcement, then, otherwise)
        }
        condition
            if let Some((
                ir::PlayerRef::AbilityController,
                ir::ObjectFilter::AllOf(filters),
                1,
            )) = control_count(condition)
                && unannounced(announcement)
                && snow_swamp(filters) =>
        {
            conditional_damage(activation, then, otherwise)
        }
        _ => None,
    }
}

fn tapped_then_exile(
    activation: ActivationSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let target = single_target(announcement)?;
    if !target_domain(target, &ir::ObjectKind::Card, ir::EventZone::Graveyard) {
        return None;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Move {
                    objects,
                    destination:
                        ir::MovementDestination::Exile {
                            visibility: ir::ExileVisibility::FaceUp,
                            arrival,
                        },
                    qualifiers,
                },
            ..
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::SetTapped {
                    objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                    tapped: false,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !first_target(objects)
        || !qualifiers.is_empty()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
    {
        return None;
    }
    let guarded = |effect| EffectSpec::Conditional {
        condition: EffectCondition::ObjectIsTapped,
        effect: Box::new(effect),
        otherwise: None,
    };
    Some((
        crate::ability_spec::activated_effects(
            activation,
            vec![one(TargetSpecPredicate::ZoneCards {
                zone: AbilityZone::Graveyard,
                card_types: vec![target_move::type_filter(&target.filter)?],
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
            })],
            vec![
                guarded(EffectSpec::Primitive(EffectPrimitive::MoveTarget(
                    ZoneMoveDestination::SharedRegion {
                        region: RegionKind::Exile,
                        placement: ZoneMovePlacement::Top,
                    }
                    .into(),
                ))),
                guarded(EffectSpec::SetTapped {
                    tapped: false,
                    recipient: EffectRecipient::Source,
                }),
            ],
            None,
        ),
        "activated.if_tapped_exile_graveyard_card_untap",
        "zone.exile_target_if_source_tapped_untap_source",
    ))
}

fn suspected(
    activation: ActivationSpec,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Option<Lowered> {
    let (ir::ObjectSet::One(ir::ObjectRef::Source), CounterKind::PlusOnePlusOne, count) =
        counters::placement(single_operation(then)?)?
    else {
        return None;
    };
    u32::try_from(count).ok()?;
    let ir::Operation::KeywordEach {
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        action: ir::ObjectKeywordAction::Suspect,
        objects: ir::ObjectSet::One(ir::ObjectRef::Source),
    } = single_operation(otherwise)?
    else {
        return None;
    };
    Some((
        crate::ability_spec::activated_effects(
            activation,
            Vec::new(),
            vec![EffectSpec::Conditional {
                condition: EffectCondition::ObjectIsSuspected,
                effect: Box::new(EffectSpec::Primitive(
                    EffectPrimitive::ChangeObjectCounters {
                        counter: Some(CounterKind::PlusOnePlusOne),
                        amount: CounterChangeAmount::Fixed(count),
                        recipient: EffectRecipient::Source,
                        optional: false,
                    },
                )),
                otherwise: Some(Box::new(EffectSpec::Primitive(
                    EffectPrimitive::AssignDesignation {
                        designation: ObjectDesignation::Suspected,
                        recipient: EffectRecipient::Source,
                        optional: false,
                    },
                ))),
            }],
            None,
        ),
        "object.suspect",
        "object.suspect",
    ))
}

fn snow_swamp(filters: &[ir::ObjectFilter]) -> bool {
    use ir::ObjectFilter::{Subtype, Supertype};
    matches!(
        filters,
        [Supertype(SuperType::Snow), Subtype(SubType::Swamp)]
            | [Subtype(SubType::Swamp), Supertype(SuperType::Snow)]
    )
}

fn green_creature(filters: &[ir::ObjectFilter]) -> bool {
    use ir::ObjectFilter::{CardType as Type, Color};
    matches!(
        filters,
        [Type(CardType::Creature), Color(ir::ManaColor::Green)]
            | [Color(ir::ManaColor::Green), Type(CardType::Creature)]
    )
}

fn conditional_prevention(
    activation: ActivationSpec,
    announcement: &ir::Announcement,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Option<Lowered> {
    let upgraded = prevention::next_damage_to_any_target(announcement, single_operation(then)?)?;
    let normal = prevention::next_damage_to_any_target(announcement, single_operation(otherwise)?)?;
    Some((
        crate::ability_spec::activated_effects(
            activation,
            vec![one(TargetSpecPredicate::Any)],
            vec![EffectSpec::Conditional {
                condition: EffectCondition::TargetIsGreenCreature,
                effect: Box::new(upgraded),
                otherwise: Some(Box::new(normal)),
            }],
            None,
        ),
        "activated.conditional_target_prevention",
        "damage.prevention.conditional_target",
    ))
}

fn conditional_damage(
    activation: ActivationSpec,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Option<Lowered> {
    let (then, false) = mass_damage::damage(single_operation(then)?, false)? else {
        return None;
    };
    let (otherwise, false) = mass_damage::damage(single_operation(otherwise)?, false)? else {
        return None;
    };
    if damage_selector(then.clone())? != damage_selector(otherwise.clone())? {
        return None;
    }
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::Conditional {
                condition: EffectCondition::SourceControllerControlsSnowSwamp,
                effect: Box::new(then),
                otherwise: Some(Box::new(otherwise)),
            }],
            duration: None,
        },
        "activated.conditional_mass_damage",
        "damage.conditional_snow_swamp",
    ))
}

fn damage_selector(mut effect: EffectSpec) -> Option<EffectSpec> {
    let EffectSpec::Primitive(EffectPrimitive::MassDamage { amount, .. }) = &mut effect else {
        return None;
    };
    *amount = crate::NumberExpr::Constant(0);
    Some(effect)
}

fn capped_source_counters(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !unannounced(announcement) {
        return None;
    }
    let ir::Operation::PutCountersCapped {
        object: ir::ObjectRef::Source,
        kind,
        amount: ir::Expr::AnnouncedX,
        at_most: ir::Expr::Constant(maximum),
    } = single_operation(body)?
    else {
        return None;
    };
    let [ir::CostPart::Mana(mana), ir::CostPart::TapSymbol] = cost.parts.as_slice() else {
        return None;
    };
    if !matches!(mana.as_slice(), [ir::ManaSymbol::X])
        || !matches!(
            limits.condition,
            Some(ir::Condition::PlayerState {
                player: ir::PlayerRef::AbilityController,
                state: ir::PlayerState::InTheirUpkeep,
            })
        )
    {
        return None;
    }
    let mut ordinary_limits = limits.clone();
    ordinary_limits.condition = None;
    let mut activation =
        super::super::activation_variable::chosen_x_activation(cost, &ordinary_limits)?;
    activation.timing = crate::ActivationTiming::during_step(crate::TriggerStep::Upkeep, true);
    Some((
        crate::ability_spec::activated_effects(
            activation,
            Vec::new(),
            vec![EffectSpec::PutSourceCountersUpToActivationX {
                counter: super::super::permanents::counter(kind)?,
                maximum: u32::try_from(*maximum).ok()?,
            }],
            None,
        ),
        "activated.put_source_counters_up_to_x",
        "counter.source_bounded_resolution_choice",
    ))
}
