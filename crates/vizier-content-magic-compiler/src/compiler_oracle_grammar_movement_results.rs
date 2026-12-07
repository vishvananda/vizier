//! Bind the result of an instruction for independent uses in its resolution body.
use oracle_ir_grammar::model::ir::{self, Instruction, ObjectSet, Operation};
use vizier_rules::RegionKind;

use crate::ability_spec::{
    ObjectCountAmount, ObjectCountConsumer, ObjectSetOperand, spell_effects,
};
use crate::{
    AbilityKind, EffectDuration, EffectRecipient, EffectSpec, ObjectSetDestruction,
    ObjectSetZoneChangeFollowup, ObjectSetZoneChangeReason, ObjectSetZoneChangeSelection,
    ZoneMoveDestination, ZoneMovePlacement,
};

use super::{Lowered, Source, object_count, ordered_objects, tokens, unannounced};
use crate::compiler::oracle_grammar::keywords;

pub(super) fn spell(
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    let target = if unannounced(announcement) {
        None
    } else {
        let target =
            super::lone_target_slot(announcement).filter(|target| target.players.is_none())?;
        let predicate = ordered_objects::permanent_target(target, false)?;
        Some(ordered_objects::bounded_group(
            &target.count,
            AbilityKind::Spell,
            predicate,
        )?)
    };
    if target
        .as_ref()
        .is_some_and(|spec| spec.count_binding != crate::TargetCountBinding::Fixed)
    {
        return None;
    }
    let mut duration = None;
    let effects = body
        .instructions
        .iter()
        .map(|instruction| {
            let Instruction::Effect { operation, result } = instruction else {
                return None;
            };
            if let Some((effect, deadline)) = snapshot_keyword(operation, target.as_ref()) {
                if duration.replace(deadline).is_some() {
                    return None;
                }
                return Some(effect);
            }
            movement(operation, target.as_ref())
                .or_else(|| bound_destruction(operation, result.0))
                .map(|effect| {
                    if result.0 == u32::MAX {
                        effect
                    } else {
                        EffectSpec::BindObjectResult {
                            result: result.0,
                            effect: Box::new(effect),
                        }
                    }
                })
                .or_else(|| counted_effect(operation, source))
        })
        .collect::<Option<Vec<_>>>()?;
    if !effects
        .iter()
        .any(|effect| matches!(effect, EffectSpec::BindObjectResult { .. }))
    {
        return None;
    }
    Some((
        spell_effects(target.into_iter().collect(), effects, duration),
        "spell.bound_object_results",
        "zone.bound_object_results",
    ))
}

fn snapshot_keyword(
    operation: &Operation,
    target: Option<&crate::TargetSpec>,
) -> Option<(EffectSpec, EffectDuration)> {
    let Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    let [ir::Change::GrantKeyword(keyword)] = changes.as_slice() else {
        return None;
    };
    let duration = match duration {
        ir::Duration::EndOfTurn => EffectDuration::UntilEndOfTurn,
        ir::Duration::Indefinite => EffectDuration::Permanent,
        _ => return None,
    };
    let selection = object_operand(objects, target)?;
    if !matches!(&selection, ObjectSetOperand::After(_))
        && !matches!(&selection, ObjectSetOperand::InRegion { objects, region: RegionKind::Battlefield }
             if matches!(objects.as_ref(), ObjectSetOperand::After(_)))
    {
        return None;
    }
    Some((
        EffectSpec::ForEachObjectSet {
            selector: selection,
            effect: Box::new(EffectSpec::GrantKeyword {
                keyword: keywords::granted_flag(keyword)?,
                recipient: EffectRecipient::Target,
            }),
        },
        duration,
    ))
}

fn bound_destruction(operation: &Operation, result: u32) -> Option<EffectSpec> {
    if result == u32::MAX {
        return None;
    }
    let Operation::Destroy {
        objects:
            ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter,
            },
        regeneration,
    } = operation
    else {
        return None;
    };
    Some(EffectSpec::DestroyObjectSet {
        method: ObjectSetDestruction::Immediate,
        selector: object_count::simple_selection(filter)?,
        conditions: Vec::new(),
        regeneration_allowed: *regeneration,
    })
}

fn movement(operation: &Operation, target: Option<&crate::TargetSpec>) -> Option<EffectSpec> {
    let Operation::Move {
        objects,
        destination,
        qualifiers,
    } = operation
    else {
        return None;
    };
    if !qualifiers.is_empty() {
        return None;
    }
    let destination = match destination {
        ir::MovementDestination::Exile {
            arrival,
            visibility: ir::ExileVisibility::FaceUp,
        } if arrival.counters.is_empty() && arrival.states.is_empty() => {
            ZoneMoveDestination::SharedRegion {
                region: RegionKind::Exile,
                placement: ZoneMovePlacement::Top,
            }
        }
        ir::MovementDestination::Battlefield {
            arrival,
            controller,
        } if arrival.controller.is_none()
            && arrival.counters.is_empty()
            && arrival.states.is_empty() =>
        {
            match controller {
                ir::EntryController::Owner if arrival.tapped => {
                    ZoneMoveDestination::OwnerBattlefieldTapped
                }
                ir::EntryController::Owner => ZoneMoveDestination::OwnerRegion {
                    region: RegionKind::Battlefield,
                    placement: ZoneMovePlacement::Top,
                },
                ir::EntryController::Player(ir::PlayerRef::AbilityController) if arrival.tapped => {
                    ZoneMoveDestination::SourceControllerBattlefieldTapped
                }
                ir::EntryController::Player(ir::PlayerRef::AbilityController) => {
                    ZoneMoveDestination::SourceControllerBattlefield
                }
                ir::EntryController::Player(_) => return None,
            }
        }
        _ => return None,
    };
    Some(EffectSpec::ObjectSetZoneChange {
        selection: ObjectSetZoneChangeSelection::Operand(object_operand(objects, target)?),
        excluded_types: Vec::new(),
        destination,
        reason: ObjectSetZoneChangeReason::Move,
        reveal: false,
        followup: ObjectSetZoneChangeFollowup::None,
    })
}

fn object_operand(
    objects: &ObjectSet,
    target: Option<&crate::TargetSpec>,
) -> Option<ObjectSetOperand> {
    match objects {
        ObjectSet::Zone {
            scope:
                ir::ZoneScope::Players {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    zone: ir::EventZone::Graveyard,
                },
            kind: ir::ObjectKind::Card,
            filter,
        } if matches!(
            filter,
            ir::ObjectFilter::Any | ir::ObjectFilter::CardType(_)
        ) || matches!(filter, ir::ObjectFilter::AnyOf(filters) if filters.iter().all(|filter| matches!(filter, ir::ObjectFilter::CardType(_)))) =>
        {
            let mut selection = object_count::simple_selection(filter)?;
            selection.region = RegionKind::Graveyard;
            selection.region_owner = Some(crate::EffectPlayer::AbilityController);
            Some(ObjectSetOperand::Region(Box::new(selection)))
        }
        ObjectSet::Targets(slot) if slot.0 == 0 && target.is_some() => {
            Some(ObjectSetOperand::AnnouncedTargets)
        }
        ObjectSet::One(ir::ObjectRef::Target { slot, index })
            if slot.0 == 0 && *index == 0 && target.is_some_and(|target| target.maximum == 1) =>
        {
            Some(ObjectSetOperand::AnnouncedTargets)
        }
        ObjectSet::Transition {
            result,
            phase: ir::ObjectPhase::Before,
        } => Some(ObjectSetOperand::Before(result.0)),
        ObjectSet::Transition {
            result,
            phase: ir::ObjectPhase::After,
        } => Some(ObjectSetOperand::After(result.0)),
        ObjectSet::InZone { objects, zone } => {
            let region = match zone {
                ir::EventZone::Exile => RegionKind::Exile,
                ir::EventZone::Battlefield => RegionKind::Battlefield,
                _ => return None,
            };
            Some(ObjectSetOperand::InRegion {
                objects: Box::new(object_operand(objects, target)?),
                region,
            })
        }
        _ => None,
    }
}

fn counted_effect(operation: &Operation, source: Source<'_>) -> Option<EffectSpec> {
    match operation {
        Operation::Draw {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::Constant(count),
        } => Some(EffectSpec::CountedObjects {
            amount: ObjectCountAmount::Constant(u32::try_from(*count).ok()?),
            consumer: ObjectCountConsumer::Draw,
        }),
        Operation::Draw { .. } => object_count::draw(operation),
        Operation::GainLife { amount, players } => object_count::life_gain(players, amount, false),
        Operation::CreateTokens { .. } => {
            let (effect, _, literal) = tokens::creation_effect(operation, source.clause)?;
            literal.is_none().then_some(effect)
        }
        _ => None,
    }
}
