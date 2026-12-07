//! Fixed Equipment modifiers and the generic-mana Equip activation.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use crate::{EffectSpec, ability_spec::static_effect_ast};

use super::{
    Lowered, base_activation_limits, generic_cost, single_operation, single_target, target_domain,
};

pub(super) fn lower(ability: &ir::Ability) -> Option<Lowered> {
    match ability {
        ir::Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected:
                ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::AttachedTo(source))),
            changes,
        } if matches!(source.as_ref(), ir::ObjectRef::Source) => {
            let [
                ir::Change::Pump {
                    power: ir::Expr::Constant(power),
                    toughness: ir::Expr::Constant(toughness),
                },
            ] = changes.as_slice()
            else {
                return None;
            };
            Some((
                static_effect_ast(EffectSpec::StaticPowerToughness {
                    power: *power,
                    toughness: *toughness,
                    selector: crate::compiler_static::attached_creature_selector(Vec::new()),
                    keyword: None,
                }),
                "static.equipped_creature",
                "continuous.attached_characteristics",
            ))
        }
        ir::Ability::Activated {
            origin: ir::ActivationOrigin::Equip,
            cost,
            limits,
            announcement,
            body,
        } if base_activation_limits(limits, true) && limits.modifiers.is_empty() => {
            let target = single_target(announcement)?;
            let ir::ObjectFilter::AllOf(filters) = &target.filter else {
                return None;
            };
            if !target_domain(
                target,
                &ir::ObjectKind::Permanent,
                ir::EventZone::Battlefield,
            ) || !matches!(
                filters.as_slice(),
                [
                    ir::ObjectFilter::CardType(CardType::Creature),
                    ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                        ir::PlayerRef::AbilityController
                    )),
                ]
            ) || !matches!(
                single_operation(body)?,
                ir::Operation::Attach {
                    attachments: ir::ObjectSet::One(ir::ObjectRef::Source),
                    host: ir::ObjectRef::Target {
                        slot: ir::TargetSlot(0),
                        index: 0
                    },
                }
            ) {
                return None;
            }
            Some(crate::compiler_equip::equip_generic(generic_cost(cost)?))
        }
        _ => None,
    }
}

pub(super) fn reattachment_activation(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    reattachment(announcement, body, false)?;
    let (activation, additional) = super::activation::fixed_cost(cost, limits)?;
    Some(crate::compiler_ordered_zones::aura_reattachment::activated(
        activation,
        additional.into_iter().collect(),
    ))
}

pub(super) fn reattachment_spell(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    reattachment(announcement, body, true)?;
    Some(crate::compiler_ordered_zones::aura_reattachment::spell())
}

fn reattachment(
    announcement: &ir::Announcement,
    body: &ir::Program,
    same_type: bool,
) -> Option<()> {
    use ir::{Instruction::Effect, ObjectFilter as F, ObjectRef, ObjectSet, Operation};
    let target = single_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let F::AllOf(filters) = &target.filter else {
        return None;
    };
    let [F::Subtype(SubType::Aura), F::AttachedTo(host)] = filters.as_slice() else {
        return None;
    };
    let F::InSet(host) = host.as_ref() else {
        return None;
    };
    if !host_type(battlefield_permanent_filter(host)?, same_type) {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::ChooseObjects {
                    player: ir::PlayerRef::AbilityController,
                    objects,
                    count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
                    constraints,
                },
            result,
        },
        Effect {
            operation:
                Operation::Attach {
                    attachments: ObjectSet::One(aura),
                    host:
                        ObjectRef::Result {
                            result: host,
                            index: 0,
                            phase: ir::ObjectPhase::After,
                        },
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !constraints.is_empty() || !announced_aura(aura) || host.0 != result.0 {
        return None;
    }
    let F::AllOf(filters) = battlefield_permanent_filter(objects)? else {
        return None;
    };
    let [types, F::Not(old), extra @ ..] = filters.as_slice() else {
        return None;
    };
    let F::SameObject(old) = old.as_ref() else {
        return None;
    };
    if !host_type(types, same_type) || !original_host(old) {
        return None;
    }
    // CR 608.2d requires attachment legality in the choice domain. The
    // published AST currently records it only on the attachment action.
    match extra {
        [] if !same_type => Some(()),
        [F::SharesTypeFrom { types, with }]
            if same_type
                && matches!(
                    types.as_slice(),
                    [CardType::Creature, CardType::Land] | [CardType::Land, CardType::Creature]
                )
                && original_host(with) =>
        {
            Some(())
        }
        _ => None,
    }
}

fn announced_aura(object: &ir::ObjectRef) -> bool {
    matches!(
        object,
        ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    )
}

fn original_host(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::AttachedTo(aura) if announced_aura(aura))
}

fn battlefield_permanent_filter(set: &ir::ObjectSet) -> Option<&ir::ObjectFilter> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = set
    else {
        return None;
    };
    Some(filter)
}

fn host_type(filter: &ir::ObjectFilter, same_type: bool) -> bool {
    use ir::ObjectFilter::{AnyOf, CardType as Type};
    if same_type {
        matches!(filter, AnyOf(types) if matches!(types.as_slice(),
            [Type(CardType::Creature), Type(CardType::Land)] | [Type(CardType::Land), Type(CardType::Creature)]))
    } else {
        matches!(filter, Type(CardType::Creature))
    }
}

pub(super) fn destroy_damage_reattach(
    event: &ir::EventSpec,
    body: &ir::Program,
    aura_host: Option<super::aura::Host>,
) -> Option<Lowered> {
    use ir::{Instruction::Effect, ObjectRef, ObjectSet, Operation, PlayerRef};
    if !aura_host.is_some_and(super::aura::Host::land)
        || !matches!(event, ir::EventSpec::Object {
            event: ir::ObjectEvent::BecomesTapped,
            objects: ir::ObjectFilter::SameObject(ObjectRef::AttachedTo(source)),
        } if matches!(source.as_ref(), ObjectRef::Source))
    {
        return None;
    }
    if let Some(lowered) = destroy_then_optional_reattach(&body.instructions) {
        return Some(lowered);
    }
    let [
        Effect {
            operation:
                Operation::Destroy {
                    objects: ObjectSet::One(ObjectRef::EventSubject),
                    regeneration: true,
                },
            ..
        },
        Effect {
            operation:
                Operation::DealDamage {
                    source: ObjectRef::Source,
                    recipients:
                        ir::Recipients::Players(ir::PlayerSet::One(PlayerRef::ControllerOf(recipient))),
                    amount: ir::Expr::Constant(amount),
                    preventable: true,
                    rider: None,
                    additional: additional_damage,
                },
            ..
        },
        Effect {
            operation:
                Operation::ChooseObjects {
                    player: PlayerRef::ControllerOf(chooser),
                    objects,
                    count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
                    constraints,
                },
            result,
        },
        Effect {
            operation:
                Operation::Attach {
                    attachments: ObjectSet::One(ObjectRef::Source),
                    host:
                        ObjectRef::Result {
                            result: host,
                            index: 0,
                            phase: ir::ObjectPhase::After,
                        },
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    (*amount > 0
        && matches!(recipient.as_ref(), ObjectRef::EventSubject)
        && matches!(chooser.as_ref(), ObjectRef::EventSubject)
        && matches!(
            battlefield_permanent_filter(objects)?,
            ir::ObjectFilter::CardType(CardType::Land)
        )
        && constraints.is_empty()
        && host.0 == result.0)
        .then(|| {
            crate::compiler_triggers::attached_tap_damage_reattach::destroy_damage_reattach(*amount)
        })
}

fn destroy_then_optional_reattach(instructions: &[ir::Instruction]) -> Option<Lowered> {
    use ir::{
        Instruction::{Effect, Optional},
        ObjectRef, ObjectSet, Operation, PlayerRef,
    };
    let [
        Effect {
            operation:
                Operation::Destroy {
                    objects: ObjectSet::One(ObjectRef::EventSubject),
                    regeneration: true,
                },
            ..
        },
        Optional {
            decider: PlayerRef::ControllerOf(decider),
            body,
        },
    ] = instructions
    else {
        return None;
    };
    let [
        Effect {
            operation:
                Operation::ChooseObjects {
                    player: PlayerRef::ControllerOf(chooser),
                    objects,
                    count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
                    constraints,
                },
            result,
        },
        Effect {
            operation:
                Operation::Attach {
                    attachments: ObjectSet::One(ObjectRef::Source),
                    host:
                        ObjectRef::Result {
                            result: host,
                            index: 0,
                            phase: ir::ObjectPhase::After,
                        },
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (matches!(decider.as_ref(), ObjectRef::EventSubject)
        && matches!(chooser.as_ref(), ObjectRef::EventSubject)
        && constraints.is_empty()
        && host.0 == result.0
        && matches!(
            battlefield_permanent_filter(objects)?,
            ir::ObjectFilter::CardType(CardType::Land)
        ))
    .then(crate::compiler_ordered_zones::destroy_then_optional_reattach)
}
