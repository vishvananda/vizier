//! Bind private library inspection, selection, reveal, movement and remainder operations.
use oracle_ir_grammar::model::{
    ir::{self, Instruction::Effect, ObjectFilter as Filter, ObjectSet as Set, Operation},
    mtg_types::SuperType,
};
use vizier_rules::MAXIMUM_BOUNDED_ITEMS;

use crate::{
    AbilityAst, AbilityZone, EffectSpec, LibraryTopAction, ResolutionObjectChoiceSpec,
    TargetSpecPredicate as Predicate, TriggerPlayer, ability_spec::spell_effects,
};

use super::super::target_move::zone_card_type_name as type_name;
use super::super::{Lowered, activation, target_move, unannounced};
use super::{Library, look, observed_subset};

const MECHANIC: &str = "zone.inspected_library_card_to_hand";

pub(super) fn spell(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    let effect = effect(announcement, body)?;
    Some((
        spell_effects(Vec::new(), vec![effect], None),
        "spell.inspected_library_card_to_hand",
        MECHANIC,
    ))
}

#[path = "compiler_oracle_grammar_inspected_hand_triggers.rs"]
mod triggers;

pub(in super::super) use triggers::lower as trigger;

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let effect = effect(announcement, body)?;
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![effect],
            duration: None,
        },
        "activated.inspected_library_card_to_hand",
        MECHANIC,
    ))
}

pub(super) fn effect(announcement: &ir::Announcement, body: &ir::Program) -> Option<EffectSpec> {
    if !unannounced(announcement) {
        return None;
    }
    let [inspect, select, steps @ ..] = body.instructions.as_slice() else {
        return None;
    };
    let (Library::Controller, count, observed) = look(inspect)? else {
        return None;
    };
    let count = u16::try_from(count).ok()?;
    if !(1..=MAXIMUM_BOUNDED_ITEMS).contains(&count) {
        return None;
    }
    let (selected, minimum, predicate) = selection(select, observed)?;
    let (reveal, steps) = match steps {
        [
            Effect {
                operation:
                    Operation::Reveal {
                        objects: Set::Selected(revealed),
                    },
                ..
            },
            rest @ ..,
        ] if revealed.0 == selected.0 => (true, rest),
        _ => (false, steps),
    };
    let [take, remainder] = steps else {
        return None;
    };
    let taken = move_to_hand(take, selected)?;
    let remainder = remainder_plan(remainder, observed, taken)?;
    Some(EffectSpec::LibraryTop(
        LibraryTopAction::ChooseInspectedCardToHand {
            count,
            remainder,
            choice: Box::new(ResolutionObjectChoiceSpec {
                predicate,
                source_player: TriggerPlayer::AbilityController,
                chooser: TriggerPlayer::AbilityController,
                minimum,
                maximum: 1,
                reveal,
            }),
        },
    ))
}

fn selection<'a>(
    instruction: &'a ir::Instruction,
    observed: &ir::ResultId,
) -> Option<(&'a ir::ResultId, u16, Predicate)> {
    use ir::{Count, Expr::Constant, PlayerRef::AbilityController};
    let Effect {
        operation:
            Operation::ChooseObjects {
                player: AbilityController,
                objects,
                count,
                constraints,
            },
        result,
    } = instruction
    else {
        return None;
    };
    if !matches!(constraints.as_slice(), [ir::SelectionConstraint::CanMoveTo { destination }]
        if owner_hand(destination))
    {
        return None;
    }
    let minimum = match count {
        Count::AsManyAsCan(Constant(1)) => 1,
        Count::UpTo(Constant(1)) => 0,
        _ => return None,
    };
    let (objects, filter) = if let Set::Matching { objects, filter } = objects {
        (objects.as_ref(), filter)
    } else {
        (objects, &Filter::Any)
    };
    observed_subset(objects, observed).then_some(())?;
    Some((result, minimum, predicate(filter)?))
}

fn move_to_hand<'a>(
    instruction: &'a ir::Instruction,
    selected: &ir::ResultId,
) -> Option<&'a ir::ResultId> {
    let Effect {
        operation:
            Operation::Move {
                objects: Set::Selected(taken),
                destination,
                qualifiers,
            },
        result,
    } = instruction
    else {
        return None;
    };
    (taken.0 == selected.0 && qualifiers.is_empty() && owner_hand(destination)).then_some(result)
}

fn remainder_plan(
    instruction: &ir::Instruction,
    observed: &ir::ResultId,
    moved: &ir::ResultId,
) -> Option<vizier_content_magic::inspected_library_hand::Remainder> {
    use ir::{
        EventZone::Library as LibraryZone, MovementDestination, PlayerRef::AbilityController,
    };
    use vizier_content_magic::inspected_library_hand::Remainder;
    let Effect { operation, .. } = instruction else {
        return None;
    };
    let (objects, remainder) = match operation {
        Operation::ReorderLibrary {
            chooser: AbilityController,
            library_owner: AbilityController,
            objects,
            end: ir::SequenceEnd::Bottom,
            order,
        } => (
            objects,
            match order {
                ir::CardOrder::Chosen => Remainder::ChosenBottom,
                ir::CardOrder::Random => Remainder::RandomBottom,
                ir::CardOrder::Preserve => return None,
            },
        ),
        Operation::Move {
            objects,
            destination: MovementDestination::OwnersGraveyard(arrival),
            qualifiers,
        } if arrival.states.is_empty() && arrival.counters.is_empty() && qualifiers.is_empty() => {
            (objects, Remainder::Graveyard(()))
        }
        _ => return None,
    };
    matches!(objects, Set::InZone { objects, zone: LibraryZone }
        if is_remainder(objects, observed, moved))
    .then_some(remainder)
}

fn owner_hand(destination: &ir::MovementDestination) -> bool {
    matches!(destination, ir::MovementDestination::OwnersHand(arrival)
        if arrival.states.is_empty() && arrival.counters.is_empty())
}

pub(super) fn is_remainder(remainder: &Set, observed: &ir::ResultId, moved: &ir::ResultId) -> bool {
    matches!(remainder, Set::Difference { objects, excluding }
        if matches!(objects.as_ref(), Set::Observed(result) if result.0 == observed.0)
            && matches!(excluding.as_ref(), Set::Union(parts)
                if matches!(parts.as_slice(), [Set::Transition { result, phase: ir::ObjectPhase::Before }]
                    if result.0 == moved.0)))
}

fn predicate(filter: &Filter) -> Option<Predicate> {
    let zone = AbilityZone::Library;
    Some(match filter {
        Filter::Any => Predicate::SourceControllerZoneCards {
            zone,
            card_types: Vec::new(),
        },
        Filter::Colorless => Predicate::SourceControllerZoneCardsWithColors {
            zone,
            card_types: Vec::new(),
            colors: vec![crate::ManaColor::Colorless],
        },
        Filter::CardType(kind) => Predicate::SourceControllerZoneCardTypes {
            zone,
            card_types: vec![type_name(kind)?],
        },
        Filter::AnyOf(filters) if super::super::search::all_permanent_types(filters) => {
            Predicate::ZonePermanentCards {
                zone,
                required_subtypes: Vec::new(),
            }
        }
        Filter::AnyOf(filters)
            if !filters.is_empty()
                && filters
                    .iter()
                    .all(|part| matches!(part, Filter::CardType(_))) =>
        {
            Predicate::SourceControllerZoneCardTypes {
                zone,
                card_types: filters
                    .iter()
                    .map(|part| match part {
                        Filter::CardType(kind) => type_name(kind),
                        _ => None,
                    })
                    .collect::<Option<_>>()?,
            }
        }
        Filter::AnyOf(filters) if !filters.is_empty() => {
            Predicate::SourceControllerZoneCardsWithAnySubtype {
                zone,
                subtypes: filters.iter().map(subtype).collect::<Option<_>>()?,
            }
        }
        Filter::Subtype(_) => Predicate::SourceControllerZoneCardsWithAnySubtype {
            zone,
            subtypes: vec![subtype(filter)?],
        },
        Filter::Color(color) => Predicate::SourceControllerZoneCardsWithColors {
            zone,
            card_types: Vec::new(),
            colors: vec![super::super::color(color)?],
        },
        Filter::AllOf(filters) => return conjunction(filters),
        _ => return None,
    })
}

fn subtype(filter: &Filter) -> Option<String> {
    let Filter::Subtype(kind) = filter else {
        return None;
    };
    Some(match kind {
        oracle_ir_grammar::model::mtg_types::SubType::Lesson => "Lesson".to_owned(),
        kind => target_move::permanent_subtype(kind)?,
    })
}

fn conjunction(filters: &[Filter]) -> Option<Predicate> {
    let ([Filter::CardType(kind), qualifier] | [qualifier, Filter::CardType(kind)]) = filters
    else {
        return None;
    };
    let zone = AbilityZone::Library;
    let card_types = vec![target_move::permanent_type(kind)?];
    match qualifier {
        Filter::Property {
            property: ir::Property::ManaValue,
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::LessOrEqual,
                    value: ir::Expr::Constant(maximum),
                },
        } => Some(Predicate::SourceControllerZoneCardsWithTypesAndManaValue {
            zone,
            card_types,
            maximum_mana_value: u32::try_from(*maximum).ok()?,
        }),
        Filter::Subtype(_) => Some(Predicate::ZoneCards {
            zone,
            card_types,
            required_supertypes: Vec::new(),
            required_subtypes: vec![subtype(qualifier)?],
        }),
        Filter::Supertype(SuperType::Basic | SuperType::Legendary) => Some(Predicate::ZoneCards {
            zone,
            card_types,
            required_supertypes: vec![
                if matches!(qualifier, Filter::Supertype(SuperType::Basic)) {
                    "Basic"
                } else {
                    "Legendary"
                }
                .to_owned(),
            ],
            required_subtypes: Vec::new(),
        }),
        _ => None,
    }
}
