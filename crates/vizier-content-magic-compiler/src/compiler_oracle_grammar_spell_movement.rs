//! Match movement with its arrival, affected set, and post-move operands.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use super::super::{Lowered, color, creature_permanent, single_target, target_move, unannounced};
use ir::{
    Expr,
    Instruction::{self, Effect},
    MovementDestination, ObjectFilter as Filter, ObjectKind, ObjectRef, ObjectSet, Operation,
    PlayerRef, PlayerSet, TargetSlot, ZoneScope,
};

pub(super) fn lower(
    announcement: &ir::Announcement,
    instructions: &[Instruction],
) -> Option<Lowered> {
    if unannounced(announcement) {
        return cloak_disguise_subset(instructions)
            .map(|()| crate::compiler_cloak::disguise_subset())
            .or_else(|| exile_creatures_then_draw(instructions));
    }
    let target = single_target(announcement)?;
    if let Some(cloak) = cloak_exiled_pile(target, instructions) {
        return Some(cloak);
    }
    match instructions {
        [Effect { operation, .. }] if creature_permanent(target) => {
            return_creature_and_auras(operation)
        }
        [
            Effect {
                result,
                operation: movement @ Operation::Move { .. },
            },
            Effect {
                operation:
                    Operation::KeywordEach {
                        action: ir::ObjectKeywordAction::Suspect,
                        actor: PlayerSet::One(PlayerRef::AbilityController),
                        objects:
                            ObjectSet::One(ObjectRef::Result {
                                result: moved,
                                phase: ir::ObjectPhase::After,
                                index: 0,
                            }),
                    },
                ..
            },
        ] if moved.0 == result.0 => {
            let (primary, _, _) = target_move::spell(target, movement)?;
            crate::compiler_suspect::suspect_returned_target(primary)
        }
        _ => None,
    }
}

pub(in super::super) fn cloak_disguise_subset(instructions: &[Instruction]) -> Option<()> {
    use PlayerRef::AbilityController;
    use ir::{Count, EventZone, ExileState, ExileVisibility, ManifestSource, ObjectPhase};
    let [
        Effect {
            result: chosen,
            operation:
                Operation::ChooseObjects {
                    player: AbilityController,
                    objects:
                        ObjectSet::Zone {
                            scope: ZoneScope::Shared(EventZone::Battlefield),
                            kind: ObjectKind::Permanent,
                            filter: Filter::AllOf(filters),
                        },
                    count: Count::AnyNumber,
                    constraints,
                },
        },
        Effect {
            result: moved,
            operation:
                Operation::Move {
                    objects: ObjectSet::Selected(selected),
                    destination:
                        MovementDestination::Exile {
                            visibility: ExileVisibility::FaceDown,
                            arrival,
                        },
                    qualifiers,
                },
        },
        Effect {
            operation:
                Operation::Manifest {
                    actor: PlayerSet::One(AbilityController),
                    source:
                        ManifestSource::Cards(ObjectSet::TransitionWhere {
                            result,
                            phase: ObjectPhase::After,
                            from: Some(EventZone::Battlefield),
                            to: Some(EventZone::Exile),
                        }),
                    cloak: true,
                    entry,
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    if filters.len() != 4
        || !filters
            .iter()
            .any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
        || !filters.iter().any(|filter| {
            matches!(
                filter,
                Filter::HasKeywordFamily(ir::KeywordFamily::Disguise)
            )
        })
        || !filters.iter().any(|filter| {
            matches!(filter, Filter::Not(inner)
            if matches!(inner.as_ref(), Filter::State(ir::ObjectState::FaceDown)))
        })
        || !filters.iter().any(|filter| {
            matches!(
                filter,
                Filter::ControlledBy(PlayerSet::One(AbilityController))
            )
        })
        || !constraints.is_empty()
        || chosen.0 != selected.0
        || !qualifiers.is_empty()
        || !arrival.counters.is_empty()
        || !matches!(
            arrival.states.as_slice(),
            [ExileState::ExilePile { shuffled: true }]
        )
        || moved.0 != result.0
        || entry.tapped
        || entry.controller.is_some()
        || !entry.counters.is_empty()
        || !entry.states.is_empty()
    {
        return None;
    }
    Some(())
}

fn cloak_exiled_pile(target: &ir::TargetSpec, instructions: &[Instruction]) -> Option<Lowered> {
    use super::super::{spell_program::bounded_count, target_domain};
    use ir::{EventZone, ExileState, ExileVisibility, ManifestSource, ObjectPhase, SequenceEnd};
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    if !target_domain(target, &ObjectKind::Permanent, EventZone::Battlefield)
        || filters.len() != 3
        || !filters.iter().any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
        || !filters.iter().any(|filter| matches!(filter, Filter::OwnedBy(PlayerSet::One(PlayerRef::AbilityController))))
        || !filters.iter().any(|filter| matches!(filter, Filter::Not(inner) if matches!(inner.as_ref(), Filter::Token)))
    {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::Move {
                    objects: ObjectSet::Union(objects),
                    destination:
                        MovementDestination::Exile {
                            visibility: ExileVisibility::FaceDown,
                            arrival,
                        },
                    qualifiers,
                },
            result: moved,
        },
        Effect {
            operation:
                Operation::Manifest {
                    actor: PlayerSet::One(PlayerRef::AbilityController),
                    source:
                        ManifestSource::Cards(ObjectSet::TransitionWhere {
                            result,
                            phase: ObjectPhase::After,
                            from: None,
                            to: Some(EventZone::Exile),
                        }),
                    cloak: true,
                    entry,
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    let ([
        ObjectSet::One(ObjectRef::Target {
            slot: TargetSlot(0),
            index: 0,
        }),
        ObjectSet::Take {
            objects: library,
            count: Expr::Constant(count),
            from: SequenceEnd::Top,
        },
    ]
    | [
        ObjectSet::Take {
            objects: library,
            count: Expr::Constant(count),
            from: SequenceEnd::Top,
        },
        ObjectSet::One(ObjectRef::Target {
            slot: TargetSlot(0),
            index: 0,
        }),
    ]) = objects.as_slice()
    else {
        return None;
    };
    if result.0 != moved.0
        || !qualifiers.is_empty()
        || !arrival.counters.is_empty()
        || !matches!(
            arrival.states.as_slice(),
            [ExileState::ExilePile { shuffled: true }]
        )
        || !entry.tapped
        || entry.controller.is_some()
        || !entry.counters.is_empty()
        || !entry.states.is_empty()
        || !matches!(
            library.as_ref(),
            ObjectSet::Zone {
                scope: ZoneScope::Players {
                    zone: EventZone::Library,
                    players: PlayerSet::One(PlayerRef::AbilityController)
                },
                kind: ObjectKind::Card,
                filter: Filter::Any,
            }
        )
    {
        return None;
    }
    Some(crate::compiler_cloak::target_and_library(
        owned_nontoken_creature(),
        bounded_count(*count).filter(|count| *count < 32)?,
    ))
}

fn return_creature_and_auras(operation: &Operation) -> Option<Lowered> {
    let Operation::Move {
        objects:
            ObjectSet::Zone {
                scope: ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ObjectKind::Permanent,
                filter: Filter::AnyOf(branches),
            },
        destination: MovementDestination::OwnersHand(arrival),
        qualifiers,
    } = operation
    else {
        return None;
    };
    if !arrival.counters.is_empty() || !arrival.states.is_empty() || !qualifiers.is_empty() {
        return None;
    }
    let ([host, Filter::AllOf(auras)] | [Filter::AllOf(auras), host]) = branches.as_slice() else {
        return None;
    };
    if !target_identity(host)
        || auras.len() != 4
        || !auras
            .iter()
            .any(|term| matches!(term, Filter::Subtype(SubType::Aura)))
        || !auras.iter().any(|term| {
            matches!(
                term,
                Filter::OwnedBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        })
        || !auras
            .iter()
            .any(|term| matches!(term, Filter::AttachedTo(host) if target_identity(host)))
    {
        return None;
    }
    let mut colors = auras.iter().find_map(|term| match term {
        Filter::Color(value) => Some(vec![color(value)?]),
        Filter::AnyOf(choices) => choices
            .iter()
            .map(|choice| match choice {
                Filter::Color(value) => color(value),
                _ => None,
            })
            .collect::<Option<Vec<_>>>(),
        _ => None,
    })?;
    if colors.is_empty() || colors.contains(&crate::ManaColor::Colorless) {
        return None;
    }
    let count = colors.len();
    colors.sort_unstable();
    colors.dedup();
    (colors.len() == count)
        .then(|| crate::compiler_zone_move::return_target_and_owned_auras(colors))
}

fn target_identity(filter: &Filter) -> bool {
    matches!(
        filter,
        Filter::SameObject(ObjectRef::Target {
            slot: TargetSlot(0),
            index: 0
        })
    )
}

fn exile_creatures_then_draw(instructions: &[Instruction]) -> Option<Lowered> {
    let [
        Effect {
            result,
            operation:
                Operation::Move {
                    objects:
                        ObjectSet::Zone {
                            scope: ZoneScope::Shared(ir::EventZone::Battlefield),
                            kind: ObjectKind::Permanent,
                            filter: Filter::AllOf(creatures),
                        },
                    destination:
                        MovementDestination::Exile {
                            visibility: ir::ExileVisibility::FaceUp,
                            arrival,
                        },
                    qualifiers,
                },
        },
        Instruction::ForEachPlayer {
            players: PlayerSet::All,
            binding,
            body,
            starting_with: None,
            in_chosen_direction: false,
        },
    ] = instructions
    else {
        return None;
    };
    let ([
        Filter::CardType(CardType::Creature),
        Filter::Color(color_value),
    ]
    | [
        Filter::Color(color_value),
        Filter::CardType(CardType::Creature),
    ]) = creatures.as_slice()
    else {
        return None;
    };
    if !qualifiers.is_empty() || !arrival.counters.is_empty() || !arrival.states.is_empty() {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::Draw {
                    players: PlayerSet::One(PlayerRef::Bound(drawing)),
                    amount: Expr::CountObjects(objects),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let ObjectSet::Matching {
        objects,
        filter: Filter::AllOf(conditions),
    } = objects.as_ref()
    else {
        return None;
    };
    let ([
        Filter::CardType(CardType::Creature),
        Filter::ControlledBy(PlayerSet::One(PlayerRef::Bound(previous))),
    ]
    | [
        Filter::ControlledBy(PlayerSet::One(PlayerRef::Bound(previous))),
        Filter::CardType(CardType::Creature),
    ]) = conditions.as_slice()
    else {
        return None;
    };
    if drawing.0 != binding.0
        || previous.0 != binding.0
        || !matches!(
            objects.as_ref(),
            ObjectSet::Transition { result: moved, phase: ir::ObjectPhase::Before } if moved.0 == result.0
        )
    {
        return None;
    }
    Some(crate::compiler_object_set_move::exile_creatures_draw(
        color(color_value)?,
    ))
}

fn owned_nontoken_creature() -> crate::TargetSpecPredicate {
    crate::TargetSpecPredicate::PermanentCharacteristics {
        required_types: vec![crate::PermanentType::Creature],
        required_supertypes: Vec::new(),
        required_subtypes: Vec::new(),
        required_keywords: Vec::new(),
        required_colors: Vec::new(),
        excluded_types: Vec::new(),
        excluded_colors: Vec::new(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: crate::TargetSpecControllerRelation::Any,
        owner: crate::TargetSpecOwnerRelation::SourceController,
        nontoken: true,
        attacking: None,
        exclude_source: false,
        comparisons: Vec::new(),
    }
}
