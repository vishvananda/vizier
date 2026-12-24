//! The resolution prompt owns its bounded selection and one consumer.
//! The engine uses the same program to identify the observed chooser and
//! to exclude impossible tap changes from the candidates (608.2d).
use super::bindings::{EventPlayer, Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use oracle_ir_grammar::model::ir;
use vizier_content_magic::public_object_selection::{
    self, Destination, Filter, SelectedEffect, Selection,
};
use vizier_rules::ProgramKind;

/// Bind a public choice to a move or tap instruction that consumes that
/// exact result. A single mandatory choice inside "may" can be declined
/// by selecting nothing. This equivalence fails for more than one object.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    if scope.extent != Extent::Whole
        || !scope.emitter.body_is_empty()
        || scope.bindings.announces()
        || !matches!(
            scope.resolution,
            Resolution::Triggered | Resolution::Activated
        )
    {
        return None;
    }
    let (steps, may) = if let [
        ir::Instruction::Optional {
            body,
            decider: ir::PlayerRef::AbilityController,
        },
    ] = body.instructions.as_slice()
    {
        (body.instructions.as_slice(), true)
    } else {
        (body.instructions.as_slice(), false)
    };
    if let Some(result) = destroy_one(lowering, scope, steps, may) {
        return Some(result);
    }
    let (choice, player, effect) = bound_effect(steps)?;
    let controller = matches!(player, ir::PlayerRef::AbilityController);
    let defender = |p: &ir::PlayerRef| matches!(p,ir::PlayerRef::DefendingPlayerOf(object) if matches!(object.as_ref(),ir::ObjectRef::Source));
    let event = matches!(player, ir::PlayerRef::EventSubject)
        && matches!(
            scope.event_player,
            EventPlayer::SpellCaster(crate::ResolutionPaymentOutcome::Paid)
                | EventPlayer::EntryActor
                | EventPlayer::TurnPlayer
        );
    let defending = defender(player) && matches!(scope.event_player, EventPlayer::Defender(None));
    if !(controller || event || defending) {
        return None;
    }
    let mut selection = choose(choice, &|p| {
        controller && matches!(p, ir::PlayerRef::AbilityController)
            || event && matches!(p, ir::PlayerRef::EventSubject)
            || defending && defender(p)
    })?;
    if may {
        if !controller || selection.count != 1 || !selection.required {
            return None;
        }
        selection.required = false;
    }
    // Plain controller moves already compose with the general predicate
    // and movement owners. Keep their broader filter vocabulary.
    if controller
        && selection.required
        && scope.resolution == Resolution::Triggered
        && matches!(effect, SelectedEffect::Move(_))
    {
        return None;
    }
    let kind = if scope.resolution == Resolution::Activated {
        ProgramKind::Resolution
    } else {
        ProgramKind::TriggerResolution
    };
    scope.bindings.source_characteristics(&mut scope.emitter)?;
    Some(
        super::players::lower_player(lowering, scope, player).and_then(|_| {
            let program = public_object_selection::program(&selection, effect, kind);
            if scope.emitter.emit_sole_program(program) {
                Ok(())
            } else {
                Err(lowering.refuse(
                    "Operation",
                    choice,
                    NodeCapability::Slot("public choice parameters"),
                ))
            }
        }),
    )
}

/// Selecting and destroying a single permanent is one engine decision.
/// The choice sees only the final pool, after any extremum and exclusions.
fn destroy_one(
    lowering: &mut Lowering,
    scope: &mut Scope,
    steps: &[ir::Instruction],
    optional: bool,
) -> Option<Lowered<()>> {
    use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation, ValueType};
    let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::ChooseObjects {
                    player: ir::PlayerRef::AbilityController,
                    objects,
                    count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
                    constraints,
                },
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::Destroy {
                    objects: ir::ObjectSet::Selected(selected),
                    regeneration,
                },
            ..
        },
    ] = steps
    else {
        return None;
    };
    if result.0 == u32::MAX || result.0 != selected.0 || !constraints.is_empty() {
        return None;
    }
    let pool = if let ir::ObjectSet::Matching { objects, .. } = objects {
        objects.as_ref()
    } else {
        objects
    };
    if !matches!(
        pool,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            ..
        }
    ) {
        return None;
    }
    let player = scope.controller();
    Some(
        super::objects::lower_objects(lowering, scope, objects).map(|set| {
            let super::objects::Objects::Set(candidates, _) = set else {
                unreachable!("battlefield set")
            };
            let mut flag = |value| {
                let out = scope.emitter.register(ValueType::Bool);
                scope.emitter.push(Operation::ConstBool { out, value });
                out
            };
            let inputs = vec![player, candidates, flag(*regeneration), flag(optional)];
            super::operation::apply(
                scope,
                ActionKind::ChooseAndDestroyOneObject,
                inputs,
                MAXIMUM_BOUNDED_ITEMS,
            );
        }),
    )
}

/// Both the suspended prompt and its consumer must refer to the same
/// selection. The printed order matters even when there is a single choice.
fn bound_effect(
    steps: &[ir::Instruction],
) -> Option<(&ir::Operation, &ir::PlayerRef, SelectedEffect)> {
    let [
        ir::Instruction::Effect {
            operation: choice @ ir::Operation::ChooseObjects { player, .. },
            result,
        },
        ir::Instruction::Effect {
            operation: consumer,
            ..
        },
    ] = steps
    else {
        return None;
    };
    let (read, effect) = selected_effect(consumer)?;
    if result.0 == u32::MAX || result.0 != read.0 {
        return None;
    }
    Some((choice, player, effect))
}

/// A targeted spell can finish with a public choice. The canonical program
/// owns the validated target through suspension and commits the first
/// operation before collecting candidates for the choice (608.2b–d).
pub(super) fn prefixed(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<vizier_rules::Program> {
    use ir::{MovementDestination, ObjectDomain, ObjectRef, ObjectSet, Operation};
    use public_object_selection::TargetedPrefix;

    let [target] = announcement.targets.as_slice() else {
        return None;
    };
    let ir::TargetKind::Object(domain) = &target.kind else {
        return None;
    };
    if !matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(1)))
        || target.distribute.is_some()
        || target.players.is_some()
    {
        return None;
    }
    let [ir::Instruction::Effect { operation, .. }, steps @ ..] = body.instructions.as_slice()
    else {
        return None;
    };
    let (choice, _, effect) = bound_effect(steps)?;
    let selection = choose(choice, &|p| matches!(p, ir::PlayerRef::AbilityController))?;
    let (objects, arrival, prefix) = if let Operation::Counter {
        objects,
        destination: MovementDestination::OwnersGraveyard(arrival),
        destination_when: None,
    } = operation
        && *domain == ObjectDomain::spell()
    {
        (objects, arrival, TargetedPrefix::Counter)
    } else if let Operation::Move {
        objects,
        destination: MovementDestination::OwnersHand(arrival),
        qualifiers,
    } = operation
        && qualifiers.is_empty()
        && *domain == ObjectDomain::permanent()
    {
        (objects, arrival, TargetedPrefix::ReturnToOwnerHand)
    } else {
        return None;
    };
    if !matches!(objects,ObjectSet::One(ObjectRef::Target {slot,index:0}) if slot.0==target.slot.0)
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
    {
        return None;
    }
    Some(public_object_selection::prefixed_program(
        prefix, &selection, effect,
    ))
}

pub(crate) fn selected_effect(
    operation: &ir::Operation,
) -> Option<(&ir::ResultId, SelectedEffect)> {
    if let ir::Operation::SetTapped {
        objects: ir::ObjectSet::Selected(objects),
        tapped,
    } = operation
    {
        Some((objects, SelectedEffect::SetTapped(*tapped)))
    } else {
        let (objects, destination) = move_objects(operation)?;
        Some((objects, SelectedEffect::Move(destination)))
    }
}

pub(crate) fn choose(
    operation: &ir::Operation,
    is_chooser: &impl Fn(&ir::PlayerRef) -> bool,
) -> Option<Selection> {
    use ir::{Count, EventZone, Expr, ObjectKind, ObjectSet, Operation, ZoneScope};
    let Operation::ChooseObjects {
        player,
        objects:
            ObjectSet::Zone {
                kind: ObjectKind::Permanent,
                scope: ZoneScope::Shared(EventZone::Battlefield),
                filter,
            },
        count,
        constraints,
    } = operation
    else {
        return None;
    };
    if !constraints.is_empty() || !is_chooser(player) {
        return None;
    }
    let required = matches!(count, Count::AsManyAsCan(_));
    let (Count::AsManyAsCan(Expr::Constant(count)) | Count::UpTo(Expr::Constant(count))) = count
    else {
        return None;
    };
    let count = u16::try_from(*count)
        .ok()
        .filter(|count| (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(count))?;
    let mut filters = Vec::new();
    collect_filters(filter, is_chooser, &mut filters)?;
    Some(Selection {
        count,
        required,
        filters,
    })
}

fn collect_filters(
    filter: &ir::ObjectFilter,
    is_chooser: &impl Fn(&ir::PlayerRef) -> bool,
    filters: &mut Vec<Filter>,
) -> Option<()> {
    use ir::{ObjectFilter as F, ObjectRef, PlayerSet};
    if matches!(filter, F::Any) {
        return Some(());
    }
    if let F::AllOf(terms) = filter {
        for term in terms {
            collect_filters(term, is_chooser, filters)?;
        }
        return Some(());
    }
    let term = if let F::ControlledBy(PlayerSet::One(player)) = filter
        && is_chooser(player)
    {
        Filter::ControlledByChooser
    } else if let F::CardType(kind) = filter {
        Filter::CardType(super::vocabulary::permanent_type(kind)?)
    } else if matches!(filter, F::Tapped) {
        Filter::Tapped(true)
    } else if let F::Not(term) = filter {
        if matches!(term.as_ref(), F::SameObject(ObjectRef::Source)) {
            Filter::OtherThanSource
        } else if let F::CardType(kind) = term.as_ref() {
            Filter::NonCardType(super::vocabulary::permanent_type(kind)?)
        } else if matches!(term.as_ref(), F::Token) {
            Filter::Nontoken
        } else if matches!(term.as_ref(), F::Tapped) {
            Filter::Tapped(false)
        } else {
            return None;
        }
    } else {
        Filter::Color(colors(filter)?)
    };
    if !filters.contains(&term) {
        filters.push(term);
    }
    (filters.len() <= 8).then_some(())
}

fn colors(filter: &ir::ObjectFilter) -> Option<vizier_content_magic::ColorSet> {
    use ir::ObjectFilter as F;
    let terms = if let F::AnyOf(terms) = filter
        && !terms.is_empty()
    {
        terms.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    let mut bits = 0;
    for term in terms {
        let F::Color(oracle_color) = term else {
            return None;
        };
        let color = super::vocabulary::fixed_color(oracle_color)?;
        if color == crate::ManaColor::Colorless && terms.len() > 1 {
            return None;
        }
        bits |= color.runtime_bit();
    }
    vizier_content_magic::ColorSet::from_bits(bits).ok()
}

fn move_objects(operation: &ir::Operation) -> Option<(&ir::ResultId, Destination)> {
    use ir::MovementDestination;
    let ir::Operation::Move {
        objects: ir::ObjectSet::Selected(result),
        destination,
        qualifiers,
    } = operation
    else {
        return None;
    };
    if !qualifiers.is_empty() {
        return None;
    }
    if let MovementDestination::OwnersHand(arrival) = destination {
        (arrival.counters.is_empty() && arrival.states.is_empty())
            .then_some((result, Destination::OwnersHand))
    } else if let MovementDestination::Exile {
        visibility: ir::ExileVisibility::FaceUp,
        arrival,
    } = destination
    {
        (arrival.counters.is_empty() && arrival.states.is_empty())
            .then_some((result, Destination::Exile))
    } else {
        None
    }
}

/// Digital physical-action policy. A successful flip contacts the chosen
/// permanent, or nothing if the controller declines. Only the observation
/// and contacts of this very flip can consume its result.
pub(crate) fn flip_contact_choice(body: &ir::Program) -> Option<()> {
    use ir::{
        Condition,
        Instruction::{Effect, If},
        ObjectFilter,
        ObjectRef::Source,
        ObjectSet, Operation,
    };
    let [
        If {
            condition:
                Condition::ObjectMatches {
                    object: Source,
                    filter: ObjectFilter::InZone(ir::ZoneScope::Shared(ir::EventZone::Battlefield)),
                },
            then,
            otherwise,
        },
        Effect {
            operation:
                Operation::Destroy {
                    objects: ObjectSet::One(Source),
                    regeneration: true,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() {
        return None;
    }
    let [
        action,
        If {
            condition,
            then,
            otherwise,
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    let receipt = FlipReceipt::read(action)?;
    if !otherwise.instructions.is_empty() || !receipt.completed(condition) {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::Destroy {
                    objects,
                    regeneration: true,
                },
            ..
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    receipt.touches_nontoken(objects).then_some(())
}

struct FlipReceipt(u32);

impl FlipReceipt {
    fn read(action: &ir::Instruction) -> Option<Self> {
        let ir::Instruction::Effect {
            operation:
                ir::Operation::PerformPhysicalAction {
                    actor: ir::PlayerRef::AbilityController,
                    action:
                        ir::PhysicalAction::FlipCard {
                            card: ir::ObjectRef::Source,
                            minimum_height: ir::PhysicalDistance::Feet(ir::Expr::Constant(1)),
                            surface: Some(ir::PhysicalSurface::Battlefield),
                        },
                },
            result,
        } = action
        else {
            return None;
        };
        (result.0 != u32::MAX).then_some(Self(result.0))
    }

    fn completed(&self, condition: &ir::Condition) -> bool {
        matches!(condition, ir::Condition::PhysicalFlip {
            result, test: ir::PhysicalFlipTest::FullTurnsAtLeast(1),
        } if result.0 == self.0)
    }

    fn touches_nontoken(&self, set: &ir::ObjectSet) -> bool {
        let ir::ObjectSet::Matching {
            objects,
            filter: ir::ObjectFilter::Not(excluded),
        } = set
        else {
            return false;
        };
        matches!(excluded.as_ref(), ir::ObjectFilter::Token)
            && matches!(objects.as_ref(), ir::ObjectSet::PhysicalContacts {
                result, relation: ir::PhysicalContact::Touches,
            } if result.0 == self.0)
    }
}
