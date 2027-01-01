//! A choice identifies its inputs, while a move publishes the objects
//! that arrived (400.7, 603.7). Bind the two receipts independently.
use super::frame::NodeBody;
use ir::{
    Count, EventZone, Instruction, ObjectFilter as F, ObjectKind, ObjectPhase, ObjectRef,
    ObjectSet, Operation, PlayerRef, PlayerSet, ZoneScope,
};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

struct Selection<'a> {
    pool: &'a ObjectSet,
    count: &'a Count,
    constraints: &'a [ir::SelectionConstraint],
    destination: &'a ir::MovementDestination,
    choice: u32,
    moved: u32,
}

impl<'a> Selection<'a> {
    fn bind(choose: &'a Instruction, movement: &'a Instruction) -> Option<Self> {
        let Instruction::Effect {
            result: choice,
            operation:
                Operation::ChooseObjects {
                    player: PlayerRef::AbilityController,
                    objects: pool,
                    count,
                    constraints,
                },
        } = choose
        else {
            return None;
        };
        let Instruction::Effect {
            result: moved,
            operation:
                Operation::Move {
                    objects: ObjectSet::Selected(selected),
                    destination,
                    qualifiers,
                },
        } = movement
        else {
            return None;
        };
        if selected.0 != choice.0
            || !qualifiers.is_empty()
            || choice.0 == u32::MAX
            || choice.0 == moved.0
        {
            return None;
        }
        Some(Self {
            pool,
            count,
            constraints,
            destination,
            choice: choice.0,
            moved: moved.0,
        })
    }
}

/// Read a filtered set of pre-move objects only from the named operation.
/// A replacement that sends an object elsewhere cannot satisfy this set.
pub(super) fn matching_departures<'a>(
    objects: &'a ObjectSet,
    producer: u32,
    destination: &EventZone,
) -> Option<&'a F> {
    let ObjectSet::Matching { objects, filter } = objects else {
        return None;
    };
    let ObjectSet::TransitionWhere {
        result,
        phase: ObjectPhase::Before,
        from: Some(EventZone::Battlefield),
        to: Some(to),
    } = objects.as_ref()
    else {
        return None;
    };
    (producer != u32::MAX && result.0 == producer && to == destination).then_some(filter)
}

fn arrivals(objects: &ObjectSet, producer: u32) -> bool {
    matches!(objects,ObjectSet::Transition{result,phase:ObjectPhase::After} if result.0==producer)
}

pub(super) fn enters_under_controller(destination: &ir::MovementDestination) -> bool {
    matches!(destination, ir::MovementDestination::Battlefield {
        controller: ir::EntryController::Player(ir::PlayerRef::AbilityController),
        arrival: ir::BattlefieldArrival { controller: None, tapped: false, counters, states },
    } if counters.is_empty() && states.is_empty())
}

/// The legal candidates come from the committed batch, including a
/// replacement destination. The entry constraint is checked before choosing.
pub(crate) fn mill_count(body: &ir::Program) -> Option<u16> {
    let [
        Instruction::Effect {
            result: milled,
            operation:
                Operation::Mill {
                    players: PlayerSet::All,
                    amount: ir::Expr::Constant(count),
                },
        },
        choose,
        movement,
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let selection = Selection::bind(choose, movement)?;
    let ObjectSet::Matching {
        filter: F::AllOf(tests),
        objects: receipt,
    } = selection.pool
    else {
        return None;
    };
    if !matches!(selection.count, Count::AsManyAsCan(ir::Expr::Constant(1)))
        || !matches!(selection.constraints,[ir::SelectionConstraint::CanMoveTo{destination}] if enters_under_controller(destination))
        || !enters_under_controller(selection.destination)
        || milled.0 == u32::MAX
        || [selection.choice, selection.moved].contains(&milled.0)
        || !arrivals(receipt, milled.0)
    {
        return None;
    }
    let type_test =
        |test: &ir::ObjectFilter| matches!(test, ir::ObjectFilter::CardType(CardType::Creature));
    let parity_test = |test: &ir::ObjectFilter| {
        matches!(
            test,
            ir::ObjectFilter::Property {
                property: ir::Property::ManaValue,
                test: ir::NumberTest::Compare {
                    comparison: ir::Comparison::SameParity,
                    value: ir::Expr::Constant(0),
                },
            }
        )
    };
    if !matches!(tests.as_slice(),[a,b] if (type_test(a)&&parity_test(b))||(parity_test(a)&&type_test(b)))
    {
        return None;
    }
    let count = u16::try_from(*count).ok()?;
    (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        .contains(&count)
        .then_some(count)
}

pub(crate) fn exile_arrivals(body: &ir::Program) -> bool {
    let [
        choose,
        movement,
        Instruction::Effect {
            operation:
                Operation::CreateDelayedTrigger {
                    event,
                    start: ir::DelayedStart::Immediately,
                    expires: None,
                    intervening_if: None,
                    body: later,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    let Some(selection) = Selection::bind(choose, movement) else {
        return false;
    };
    if selection.moved == u32::MAX
        || !matches!(selection.count, Count::AnyNumber)
        || !selection.constraints.is_empty()
        || !matches!(selection.pool,ObjectSet::Zone{kind:ObjectKind::Permanent,scope:ZoneScope::Shared(EventZone::Battlefield),filter} if own_other_nonlands(filter))
        || !matches!(selection.destination,ir::MovementDestination::Exile{visibility:ir::ExileVisibility::FaceUp,arrival} if arrival.states.is_empty()&&arrival.counters.is_empty())
        || !matches!(
            event.as_ref(),
            ir::EventSpec::Turn {
                players: PlayerSet::All,
                point: ir::TurnPoint::EndStepBegins
            }
        )
    {
        return false;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::Move {
                    objects:
                        ObjectSet::InZone {
                            objects,
                            zone: EventZone::Exile,
                        },
                    destination,
                    qualifiers,
                },
            ..
        },
    ] = later.instructions.as_slice()
    else {
        return false;
    };
    qualifiers.is_empty()
        && arrivals(objects, selection.moved)
        && enters_under_controller(destination)
}

fn own_other_nonlands(filter: &F) -> bool {
    let F::AllOf(parts) = filter else {
        return false;
    };
    if parts.len() != 4 {
        return false;
    }
    let nonland = parts.iter().filter(|part| matches!(part, F::Not(inner) if matches!(inner.as_ref(), F::CardType(CardType::Land)))).count();
    let controlled = parts
        .iter()
        .filter(|part| {
            matches!(
                part,
                F::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        })
        .count();
    let owned = parts
        .iter()
        .filter(|part| {
            matches!(
                part,
                F::OwnedBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        })
        .count();
    let other = parts.iter().filter(|part| matches!(part, F::Not(inner) if matches!(inner.as_ref(), F::SameObject(ObjectRef::Source)))).count();
    (nonland, controlled, owned, other) == (1, 1, 1, 1)
}

impl Selection<'_> {
    /// The engine can stage a mandatory selection of one controlled land.
    /// The source itself remains eligible for the choice.
    fn land_return(&self) -> Option<crate::ResolutionObjectChoiceSpec> {
        let ObjectSet::Zone {
            scope: ZoneScope::Shared(EventZone::Battlefield),
            kind: ObjectKind::Permanent,
            filter: F::AllOf(filters),
        } = self.pool
        else {
            return None;
        };
        if !matches!(self.count, Count::AsManyAsCan(ir::Expr::Constant(1)))
            || !self.constraints.is_empty()
            || !matches!(self.destination,ir::MovementDestination::OwnersHand(arrival)
                if arrival.counters.is_empty() && arrival.states.is_empty())
            || !matches!(
                filters.as_slice(),
                [
                    F::CardType(CardType::Land),
                    F::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
                ] | [
                    F::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
                    F::CardType(CardType::Land)
                ]
            )
        {
            return None;
        }
        Some(crate::compiler_land_entry_return::land_choice())
    }

    /// Test the subtype and source identity before moving, then guard the
    /// follow-up with the actual destination (rules 400.7 and 614.6).
    fn other_subtype(&self, condition: &ir::Condition) -> Option<&'static str> {
        let ir::Condition::Compare {
            left: ir::Expr::CountObjects(set),
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::Greater,
                    value: ir::Expr::Constant(0),
                },
        } = condition
        else {
            return None;
        };
        let F::AllOf(filters) = matching_departures(set, self.moved, &EventZone::Hand)? else {
            return None;
        };
        let ([F::Subtype(subtype), F::Not(excluded)] | [F::Not(excluded), F::Subtype(subtype)]) =
            filters.as_slice()
        else {
            return None;
        };
        if !matches!(excluded.as_ref(), F::SameObject(ObjectRef::Source)) {
            return None;
        }
        super::vocabulary::permanent_subtype_name(subtype)
    }
}

fn return_followup(program: &ir::Program) -> Option<NodeBody> {
    let [
        choice,
        movement,
        Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    let selection = Selection::bind(choice, movement)?;
    let choice = selection.land_return()?;
    let subtype = selection.other_subtype(condition)?;
    if !otherwise.instructions.is_empty() {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::Surveil {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: ir::Expr::Constant(count),
                },
            ..
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    let count = u16::try_from(*count)
        .ok()
        .filter(|value| (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(value))?;
    let mut body = NodeBody::from_program(vizier_content_magic::land_entry_return::program(Some(
        (subtype, count),
    )));
    body.object_choice = Some(Box::new(choice));
    body.keyword_actions.insert("Surveil");
    Some(body)
}

pub(super) fn entry(program: &ir::Program) -> Option<NodeBody> {
    if let Some(body) = return_followup(program) {
        return Some(body);
    }
    if let Some(count) = mill_count(program) {
        let mut body =
            NodeBody::from_program(vizier_rules::milled_creature_action::program(count)?);
        body.keyword_actions.insert("Mill");
        return Some(body);
    }
    if !exile_arrivals(program) {
        return None;
    }
    let mut body =
        NodeBody::from_program(vizier_content_magic::selected_owned_nonland_exile_return_program());
    body.scheduled = Some(Box::new(super::group::scheduled_part(
        crate::TriggerStep::End,
        vizier_content_magic::captured_exile_set_return_to_battlefield_program(),
    )));
    Some(body)
}
