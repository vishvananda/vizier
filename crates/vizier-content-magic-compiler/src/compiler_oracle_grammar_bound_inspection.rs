//! Bind inspected objects to a choice and later zone moves.

use oracle_ir_grammar::model::ir;
use vizier_content_magic::{
    bound_inspection_filter::{InspectionFilter, InspectionPredicate},
    bound_library_inspection::InspectedSelection,
    bound_library_move::Destination,
};

use crate::{
    AbilityAst, EffectPlayer, EffectSpec,
    ability_spec::{
        LibraryMoveSet, LibrarySelection, SelectedLibraryEffect, TargetSpec, spell_effects,
    },
};

use super::super::{Lowered, activation, is_source_entry, single_operation, unannounced};
use super::{Library, look, observed_subset, private_inspection, top};

const MECHANIC: &str = "library.move_inspected_card";

pub(super) fn spell(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    let (targets, effect) = effect(announcement, body)?;
    Some((
        spell_effects(targets, vec![effect], None),
        "spell.move_inspected_card",
        MECHANIC,
    ))
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let (targets, effect) = effect(announcement, body)?;
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets,
            mode_choice: None,
            effects: vec![effect],
            duration: None,
        },
        "activated.move_inspected_card",
        MECHANIC,
    ))
}

pub(in super::super) fn source_entry(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !is_source_entry(event) {
        return None;
    }
    let (ability_targets, effect) = effect(announcement, body)?;
    let mut ast = crate::compiler_triggers::source_entry_trigger_ast(None, None, vec![effect]);
    let AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        return None;
    };
    *targets = ability_targets;
    Some((ast, "trigger.source_entry_move_inspected_card", MECHANIC))
}

fn effect(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<(Vec<TargetSpec>, EffectSpec)> {
    let [inspect, tail @ ..] = body.instructions.as_slice() else {
        return None;
    };
    let (owner, count, observed) = look(inspect)?;
    let inspected_count = u16::try_from(count).ok()?;
    let (selection, steps) = match tail {
        [
            ir::Instruction::Optional {
                body,
                decider: ir::PlayerRef::AbilityController,
            },
        ] if inspected_count == 1 => {
            let (objects, destination) = move_operands(single_operation(body)?)?;
            if matches!(destination, Destination::Battlefield { .. }) {
                return None;
            }
            // An adjacent repeat of the top expression denotes the same card
            // before anything can move it. Retain its identity over suspension.
            if !reads_observation(objects, observed) && top(objects) != Some((owner, 1)) {
                return None;
            }
            (
                InspectedSelection {
                    inspected_count,
                    maximum: 1,
                    require_count: false,
                    filter: InspectionFilter::default(),
                    battlefield_eligibility: false,
                },
                vec![movement(LibraryMoveSet::Selected, destination)],
            )
        }
        [choose, steps @ ..] => {
            let (selection, chosen, constraint) = selection(choose, observed, inspected_count)?;
            let (reveal, steps) = match steps {
                [reveal, _, _] if reveals_selection(reveal, chosen) => (true, &steps[1..]),
                steps => (false, steps),
            };
            let [selected_move, remaining_move] = steps else {
                return None;
            };
            let ((objects, destination), moved) = instruction_move(selected_move)?;
            if !matches!(objects, ir::ObjectSet::Selected(result) if result.0 == chosen.0)
                || constraint.is_some_and(|constraint| destination != constraint)
                || (matches!(destination, Destination::Battlefield { .. })
                    && !selection.filter.requires_permanent_type())
                || (selection.maximum > 1 && destination == Destination::OwnersGraveyard)
                || (!selection.require_count
                    && selection.maximum == 1
                    && super::inspected_hand::effect(announcement, body).is_some())
            {
                return None;
            }
            let remainder = remaining_effect(remaining_move, observed, moved, owner)?;
            let mut effects = Vec::with_capacity(4);
            effects.extend(reveal.then_some(SelectedLibraryEffect::Reveal));
            effects.push(movement(LibraryMoveSet::Selected, destination));
            if matches!(
                remainder,
                SelectedLibraryEffect::Move {
                    objects: LibraryMoveSet::OrderedRemainder,
                    ..
                } | SelectedLibraryEffect::Place {
                    objects: LibraryMoveSet::OrderedRemainder,
                    ..
                }
            ) {
                if owner != Library::Controller
                    || !matches!(
                        destination,
                        Destination::OwnersHand | Destination::Battlefield { .. }
                    )
                    || (selection.maximum == 1
                        && super::inspected_hand::effect(announcement, body).is_some())
                {
                    return None;
                }
                effects.push(SelectedLibraryEffect::OrderRemainder);
            }
            effects.push(remainder);
            (selection, effects)
        }
        [] => return None,
    };
    let (owner, targets) = match owner {
        Library::Controller if unannounced(announcement) => {
            (EffectPlayer::AbilityController, vec![])
        }
        Library::Target => (
            EffectPlayer::Target,
            vec![private_inspection::player_target(announcement)?],
        ),
        Library::Controller => return None,
    };
    Some((
        targets,
        EffectSpec::SelectedLibraryEffects {
            selection: LibrarySelection::Inspected(selection),
            chooser: EffectPlayer::AbilityController,
            library_owner: owner,
            optional: false,
            steps,
        },
    ))
}

fn reads_observation(objects: &ir::ObjectSet, observed: &ir::ResultId) -> bool {
    observed.0 != u32::MAX
        && (matches!(objects, ir::ObjectSet::Observed(id) if id.0 == observed.0)
            || observed_subset(objects, observed))
}

fn selection<'a>(
    instruction: &'a ir::Instruction,
    observed: &ir::ResultId,
    inspected_count: u16,
) -> Option<(InspectedSelection, &'a ir::ResultId, Option<Destination>)> {
    let ir::Instruction::Effect {
        operation:
            ir::Operation::ChooseObjects {
                player: ir::PlayerRef::AbilityController,
                objects,
                count,
                constraints,
            },
        result,
    } = instruction
    else {
        return None;
    };
    let (maximum, require_count) = selection_count(count, inspected_count)?;
    let constraint = match constraints.as_slice() {
        [] => None,
        [ir::SelectionConstraint::CanMoveTo { destination }] => {
            Some(plain_destination(destination)?)
        }
        _ => return None,
    };
    let (objects, filter) = if let ir::ObjectSet::Matching { objects, filter } = objects {
        (objects.as_ref(), selection_filter(filter)?)
    } else {
        (objects, InspectionFilter::default())
    };
    reads_observation(objects, observed).then_some(())?;
    Some((
        InspectedSelection {
            inspected_count,
            maximum,
            require_count,
            filter,
            battlefield_eligibility: matches!(constraint, Some(Destination::Battlefield { .. })),
        },
        result,
        constraint,
    ))
}

fn selection_count(count: &ir::Count, domain_bound: u16) -> Option<(u16, bool)> {
    match count {
        ir::Count::AsManyAsCan(ir::Expr::Constant(count)) => {
            Some((u16::try_from(*count).ok()?, true))
        }
        ir::Count::UpTo(ir::Expr::Constant(count)) => Some((u16::try_from(*count).ok()?, false)),
        ir::Count::AnyNumber => Some((domain_bound, false)),
        _ => None,
    }
}

fn reveals_selection(instruction: &ir::Instruction, selected: &ir::ResultId) -> bool {
    matches!(instruction, ir::Instruction::Effect {
        operation: ir::Operation::Reveal { objects: ir::ObjectSet::Selected(revealed) },
        ..
    } if revealed.0 == selected.0)
}

fn selection_filter(filter: &ir::ObjectFilter) -> Option<InspectionFilter> {
    use InspectionPredicate as Predicate;
    let mut terms = Vec::new();
    append_predicates(filter, &mut terms)?;
    // Keep each old compact filter's canonical instruction order.
    terms.sort_by_key(|term| match term {
        Predicate::CardTypes { exclude: false, .. } => 0,
        Predicate::CardTypes { exclude: true, .. } => 1,
        Predicate::MaximumManaValue(_) => 2,
        Predicate::Power(..) => 3,
        _ => 4,
    });
    Some(InspectionFilter(terms))
}

fn append_predicates(
    filter: &ir::ObjectFilter,
    terms: &mut Vec<InspectionPredicate>,
) -> Option<()> {
    use InspectionPredicate as Predicate;
    use ir::ObjectFilter;
    let predicate = if let Some(mask) = type_mask(filter) {
        Predicate::CardTypes {
            mask,
            exclude: false,
        }
    } else {
        match filter {
            ObjectFilter::Any => return Some(()),
            ObjectFilter::AllOf(terms_to_lower) => {
                for term in terms_to_lower {
                    append_predicates(term, terms)?;
                }
                return Some(());
            }
            ObjectFilter::AnyOf(arms)
                if (2..=vizier_rules::MAXIMUM_OBJECT_SUBSETS).contains(&arms.len()) =>
            {
                let alternatives = arms
                    .iter()
                    .map(selection_filter)
                    .collect::<Option<Vec<_>>>()?;
                if alternatives.iter().any(|arm| arm.0.is_empty()) {
                    return Some(());
                }
                Predicate::Any(alternatives)
            }
            ObjectFilter::Not(part) => {
                let mask = type_mask(part)?;
                if let Some(Predicate::CardTypes { mask: prior, .. }) = terms
                    .iter_mut()
                    .find(|term| matches!(term, Predicate::CardTypes { exclude: true, .. }))
                {
                    *prior |= mask;
                    return Some(());
                }
                Predicate::CardTypes {
                    mask,
                    exclude: true,
                }
            }
            ObjectFilter::Subtype(value) => {
                Predicate::Subtype(super::super::target_move::permanent_subtype(value)?)
            }
            ObjectFilter::Supertype(value) => {
                Predicate::Supertype(super::super::search::runtime_supertype(value))
            }
            ObjectFilter::Color(value) => {
                let color = super::super::color(value)?;
                if color == vizier_content_magic::ManaColor::Colorless {
                    return None;
                }
                Predicate::Color(color)
            }
            ObjectFilter::State(ir::ObjectState::DoubleFaced) => {
                Predicate::CardProperty(vizier_rules::CardProperty::DoubleFaced)
            }
            ObjectFilter::State(ir::ObjectState::HasX) => {
                Predicate::CardProperty(vizier_rules::CardProperty::ManaCostContainsX)
            }
            ObjectFilter::Property {
                property: ir::Property::ManaValue,
                test:
                    ir::NumberTest::Compare {
                        comparison: ir::Comparison::LessOrEqual,
                        value: ir::Expr::Constant(value),
                    },
            } if *value >= 0 => Predicate::MaximumManaValue(*value),
            ObjectFilter::Property {
                property: ir::Property::Power,
                test:
                    ir::NumberTest::Compare {
                        comparison,
                        value: ir::Expr::Constant(bound),
                    },
            } => Predicate::Power(super::super::integer_comparison(comparison)?, *bound),
            _ => return None,
        }
    };
    terms.push(predicate);
    Some(())
}

fn type_mask(filter: &ir::ObjectFilter) -> Option<u8> {
    use super::super::search::region_card_type;
    use ir::ObjectFilter;
    match filter {
        ObjectFilter::CardType(kind) => Some(region_card_type(kind)?.runtime_bit()),
        ObjectFilter::AnyOf(filters) if !filters.is_empty() => filters
            .iter()
            .try_fold(0, |mask, filter| Some(mask | type_mask(filter)?)),
        _ => None,
    }
}

fn instruction_move(
    instruction: &ir::Instruction,
) -> Option<((&ir::ObjectSet, Destination), &ir::ResultId)> {
    let ir::Instruction::Effect { operation, result } = instruction else {
        return None;
    };
    Some((move_operands(operation)?, result))
}

fn move_operands(operation: &ir::Operation) -> Option<(&ir::ObjectSet, Destination)> {
    let ir::Operation::Move {
        objects,
        destination,
        qualifiers,
    } = operation
    else {
        return None;
    };
    qualifiers.is_empty().then_some(())?;
    Some((objects, plain_destination(destination)?))
}

fn plain_destination(destination: &ir::MovementDestination) -> Option<Destination> {
    let (destination, player) = super::super::search::selected_destination(destination)?;
    (player == EffectPlayer::AbilityController).then_some(destination)
}

fn remaining_effect(
    instruction: &ir::Instruction,
    observed: &ir::ResultId,
    moved: &ir::ResultId,
    owner: Library,
) -> Option<SelectedLibraryEffect> {
    let ir::Instruction::Effect { operation, .. } = instruction else {
        return None;
    };
    match operation {
        ir::Operation::ReorderLibrary {
            chooser: ir::PlayerRef::AbilityController,
            library_owner,
            objects,
            end,
            order,
        } if super::library(library_owner) == Some(owner)
            && remaining_in_library(objects, observed, moved) =>
        {
            let (objects, random) = match order {
                ir::CardOrder::Random => (LibraryMoveSet::ObservedInLibrary, true),
                ir::CardOrder::Chosen => (LibraryMoveSet::OrderedRemainder, false),
                ir::CardOrder::Preserve => return None,
            };
            Some(SelectedLibraryEffect::Place {
                objects,
                bottom: matches!(end, ir::SequenceEnd::Bottom),
                random,
            })
        }
        operation => {
            let (objects, destination) = move_operands(operation)?;
            remaining_in_library(objects, observed, moved).then(|| {
                let source = if destination == Destination::OwnersGraveyard {
                    LibraryMoveSet::OrderedRemainder
                } else {
                    LibraryMoveSet::ObservedInLibrary
                };
                movement(source, destination)
            })
        }
    }
}

fn remaining_in_library(
    objects: &ir::ObjectSet,
    observed: &ir::ResultId,
    moved: &ir::ResultId,
) -> bool {
    let ir::ObjectSet::InZone {
        objects,
        zone: ir::EventZone::Library,
    } = objects
    else {
        return false;
    };
    // A completed zone change leaves no live before-incarnation in the
    // library. The current-zone filter therefore also excludes the actual
    // transitions, while keeping any observed card whose move was prevented.
    matches!(objects.as_ref(), ir::ObjectSet::Observed(result) if result.0 == observed.0)
        || super::inspected_hand::is_remainder(objects, observed, moved)
}

fn movement(objects: LibraryMoveSet, destination: Destination) -> SelectedLibraryEffect {
    SelectedLibraryEffect::Move {
        objects,
        destination,
        controller: EffectPlayer::AbilityController,
    }
}
