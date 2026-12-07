//! Activated movements and shared creature-type effects using an Aura's host.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::RegionKind;

use crate::{
    AbilityAst, ActivationSpec, AdditionalCostSpec, EffectDuration, EffectPrimitive, EffectSpec,
    MagicAttachedMovementPolicy, NumberExpr, SourceMovement, SourceMovementObject,
    ZoneMoveDestination, ZoneMovePlacement,
};

use super::Lowered;

pub(super) fn lower(
    activation: &ActivationSpec,
    additional: Option<&AdditionalCostSpec>,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let (effects, duration, syntax, mechanic) = match operation {
        ir::Operation::Move {
            objects,
            destination,
            qualifiers,
        } if qualifiers.is_empty() => {
            let (effects, syntax, mechanic) = movement(objects, destination)?;
            (effects, None, syntax, mechanic)
        }
        ir::Operation::CreateContinuousEffect {
            source: ir::ObjectRef::Source,
            affected: ir::EffectSubjects::Objects(objects),
            duration: ir::Duration::EndOfTurn,
            evaluation: ir::EffectEvaluation::Snapshot,
            changes,
        } if shared_creature_types(objects) => {
            let (effects, syntax, mechanic) =
                if let [ir::Change::GrantKeyword(keyword)] = changes.as_slice() {
                    crate::compiler_activated_aura_type_grant::effects(
                        super::super::keywords::granted_flag(keyword)?,
                    )
                } else {
                    shared_type_pump(changes)?
                };
            (
                effects,
                Some(EffectDuration::UntilEndOfTurn),
                syntax,
                mechanic,
            )
        }
        _ => return None,
    };
    Some((
        AbilityAst::ActivatedEffects {
            activation: activation.clone(),
            additional_costs: additional.cloned().into_iter().collect(),
            targets: Vec::new(),
            mode_choice: None,
            effects,
            duration,
        },
        syntax,
        mechanic,
    ))
}

fn movement(
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<(Vec<EffectSpec>, &'static str, &'static str)> {
    use ir::{ExileVisibility, LibraryPosition, MovementDestination as Destination, MovementOrder};
    if let Destination::OwnersHand(arrival) = destination
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && let Some([first, second]) = battlefield_union(objects)
        && matches!(
            (first, second),
            (ir::ObjectFilter::SameObject(attached), ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
                | (ir::ObjectFilter::SameObject(ir::ObjectRef::Source), ir::ObjectFilter::SameObject(attached))
                if is_host(attached)
        )
    {
        return Some((
            vec![
                move_host(ZoneMoveDestination::OwnerHand, false),
                EffectSpec::Primitive(EffectPrimitive::MoveSource(SourceMovement {
                    object: SourceMovementObject::Source,
                    optional: false,
                    followup: None,
                    destination: ZoneMoveDestination::OwnerHand,
                })),
            ],
            "activated.return_attached_creature_and_source_aura",
            "zone.return_attached_creature_and_source_aura",
        ));
    }
    if !matches!(objects, ir::ObjectSet::One(attached) if is_host(attached)) {
        return None;
    }
    let (effect, syntax, mechanic) = match destination {
        Destination::Exile {
            visibility: ExileVisibility::FaceUp,
            arrival,
        } if arrival.counters.is_empty() && arrival.states.is_empty() => (
            move_host(
                ZoneMoveDestination::SharedRegion {
                    region: RegionKind::Exile,
                    placement: ZoneMovePlacement::Top,
                },
                false,
            ),
            "activated.exile_attached_creature",
            "zone.exile_attached_object",
        ),
        Destination::OwnersHand(arrival)
            if arrival.counters.is_empty() && arrival.states.is_empty() =>
        {
            (
                move_host(ZoneMoveDestination::OwnerHand, false),
                "activated.return_attached_creature_to_owner_hand",
                "zone.return_attached_creature_to_owner_hand",
            )
        }
        Destination::Library {
            position,
            order: MovementOrder::DestinationDefault,
            arrival,
        } if arrival.counters.is_empty() && arrival.states.is_empty() => match position {
            LibraryPosition::Shuffled => (
                move_host(
                    ZoneMoveDestination::OwnerRegion {
                        region: RegionKind::Library,
                        placement: ZoneMovePlacement::Top,
                    },
                    true,
                ),
                "activated.shuffle_attached_object_into_owner_library",
                "zone.shuffle_attached_object_into_owner_library",
            ),
            LibraryPosition::FromTop(ir::Expr::Constant(position)) => (
                EffectSpec::PositionAttachedObjectInLibrary {
                    from_top: u32::try_from(*position)
                        .ok()
                        .filter(|position| *position > 0)?,
                },
                "activated.attached_creature_library_position",
                "zone.attached_creature_library_position",
            ),
            _ => return None,
        },
        _ => return None,
    };
    Some((vec![effect], syntax, mechanic))
}

fn move_host(destination: ZoneMoveDestination, shuffle_library: bool) -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::MoveAttachedObject {
        policy: MagicAttachedMovementPolicy {
            tapped: false,
            shuffle_library,
        },
        destination,
    })
}

fn is_host(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::AttachedToCurrentOrLastKnown(source) if matches!(source.as_ref(), ir::ObjectRef::Source))
}

fn battlefield_union(objects: &ir::ObjectSet) -> Option<&[ir::ObjectFilter]> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AnyOf(filters),
    } = objects
    else {
        return None;
    };
    Some(filters)
}

fn shared_creature_types(objects: &ir::ObjectSet) -> bool {
    use ir::ObjectFilter::{AllOf, CardType as Type, SameObject, Shares};
    let Some([AllOf(filters), SameObject(attached)] | [SameObject(attached), AllOf(filters)]) =
        battlefield_union(objects)
    else {
        return false;
    };
    is_host(attached)
        && matches!(
            filters.as_slice(),
            [Type(CardType::Creature), Shares { property: ir::DistinctProperty::CreatureTypes, with }]
                | [Shares { property: ir::DistinctProperty::CreatureTypes, with }, Type(CardType::Creature)]
                if is_host(with)
        )
}

fn shared_type_pump(
    changes: &[ir::Change],
) -> Option<(Vec<EffectSpec>, &'static str, &'static str)> {
    let (pump, keyword) = match changes {
        [pump] => (pump, None),
        [pump, ir::Change::GrantKeyword(keyword)] => {
            (pump, Some(super::super::keywords::granted_flag(keyword)?))
        }
        _ => return None,
    };
    let ir::Change::Pump {
        power: ir::Expr::Constant(power),
        toughness: ir::Expr::Constant(toughness),
    } = pump
    else {
        return None;
    };
    Some(
        crate::compiler_activated::aura::attached_type_pump::effects(
            [
                NumberExpr::Constant(*power),
                NumberExpr::Constant(*toughness),
            ],
            keyword,
        ),
    )
}
