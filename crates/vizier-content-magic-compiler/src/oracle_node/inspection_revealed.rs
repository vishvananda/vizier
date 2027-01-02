//! A reveal of a selection creates another observation (rules 701.20,
//! 608.2c). Its members can be filtered as seen, then tested for current
//! membership of the library independently at each subsequent move.
use super::{
    ActionKind, Capability, Destination, InspectedSelection, InspectionDomain, Lowered, Lowering,
    NodeCapability, Operation, Register, Remainder, Scope, SelectorKind, ValueType, emit_remainder,
    inspection_filter, ir, movement, search,
};
use crate::oracle_node::{choose_domain, values, vocabulary};
use ir::{EventZone, Expr, Instruction, ObjectSet, PlayerRef::AbilityController};
use vizier_content_magic::bound_library_inspection::SelectionInputs;

pub(super) struct Bound<'a> {
    selection: InspectedSelection,
    limit: Option<&'a Expr>,
    hand_eligibility: bool,
    steps: Vec<Step>,
}

enum Step {
    PlaceRest { bottom: bool },
    Move { mask: Option<u8>, to: Destination },
}

fn library(set: &ObjectSet) -> Option<&ObjectSet> {
    if let ObjectSet::InZone {
        zone: EventZone::Library,
        objects,
    } = set
    {
        Some(objects)
    } else {
        None
    }
}

fn names(set: &ObjectSet, result: u32) -> bool {
    matches!(set, ObjectSet::Observed(id) if id.0 == result)
}

fn maximum(limit: &Expr) -> Option<u16> {
    let constant = |expr: &Expr| {
        if let Expr::Constant(value) = expr {
            u16::try_from(*value).ok()
        } else {
            None
        }
    };
    if let Expr::Conditional {
        then, otherwise, ..
    } = limit
    {
        Some(constant(then)?.max(constant(otherwise)?))
    } else {
        constant(limit)
    }
}

/// Bind each consumer to its producer. A random order takes the complement
/// of the reveal, even if an earlier move was prevented. A move takes only
/// original incarnations, so overlapping predicates can share a card.
pub(super) fn bind<'a>(
    ids: [u32; 3],
    window: u16,
    quality: &ir::ObjectFilter,
    limit: &'a Expr,
    constraints: &[ir::SelectionConstraint],
    tail: &[Instruction],
) -> Option<Bound<'a>> {
    let [observed, _, shown] = ids;
    let mut used = std::collections::BTreeSet::from(ids);
    if used.len() != ids.len() || used.contains(&u32::MAX) {
        return None;
    }
    let maximum = maximum(limit)?;
    if !(1..=window).contains(&maximum) {
        return None;
    }
    let hand_eligibility = match constraints {
        [] => false,
        [ir::SelectionConstraint::CanMoveTo { destination }]
            if search::selected_destination(destination)? == Destination::OwnersHand =>
        {
            true
        }
        _ => return None,
    };
    let mut steps = Vec::new();
    let mut ordered = false;
    let mut covered = 0;
    for step in tail {
        let Instruction::Effect { operation, result } = step else {
            return None;
        };
        if !used.insert(result.0) {
            return None;
        }
        if let ir::Operation::ReorderLibrary {
            chooser: AbilityController,
            library_owner: AbilityController,
            objects,
            order: ir::CardOrder::Random,
            end,
        } = operation
        {
            let ObjectSet::Difference { objects, excluding } = library(objects)? else {
                return None;
            };
            if ordered || !names(objects, observed) || !names(excluding, shown) {
                return None;
            }
            ordered = true;
            steps.push(Step::PlaceRest {
                bottom: matches!(end, ir::SequenceEnd::Bottom),
            });
        } else {
            let (cards, to, _) = movement(step)?;
            let moved = library(cards)?;
            let (source, mask) = if let ObjectSet::Matching { objects, filter } = moved {
                if matches!(to, Destination::Battlefield { .. })
                    && !inspection_filter::selection_filter(filter)?.requires_permanent_type()
                {
                    return None;
                }
                (objects.as_ref(), Some(vocabulary::type_mask(filter)?))
            } else {
                (moved, None)
            };
            if !names(source, shown)
                || (hand_eligibility && (mask.is_some() || to != Destination::OwnersHand))
                || (!matches!(
                    to,
                    Destination::OwnersHand | Destination::Battlefield { .. }
                ))
                || (mask.is_none()
                    && matches!(to, Destination::Battlefield { .. })
                    && !inspection_filter::selection_filter(quality)?.requires_permanent_type())
            {
                return None;
            }
            covered |= mask.unwrap_or(u8::MAX);
            steps.push(Step::Move { mask, to });
        }
    }
    if !ordered || (covered != u8::MAX && vocabulary::type_mask(quality)? & !covered != 0) {
        return None;
    }
    Some(Bound {
        selection: InspectedSelection {
            inspected_count: window,
            computed: None,
            maximum,
            require_count: false,
            filter: inspection_filter::selection_filter(quality)?,
            battlefield_eligibility: false,
        },
        limit: (!matches!(limit, Expr::Constant(_))).then_some(limit),
        hand_eligibility,
        steps,
    })
}

impl Bound<'_> {
    pub(super) fn emit(
        &self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        program: &ir::Program,
    ) -> Lowered<()> {
        let viewer = scope.controller();
        let count = if let Some(limit) = self.limit {
            let cap = values::lower_int(lowering, scope, limit)?;
            scope.emitter.begin_body();
            Some(cap)
        } else {
            None
        };
        let inputs = SelectionInputs {
            count,
            hand_eligibility: self.hand_eligibility,
        };
        self.emit_selection(scope, viewer, inputs).ok_or_else(|| {
            lowering.refuse(
                "Program",
                program,
                NodeCapability::Engine("revealed library selection"),
            )
        })
    }

    fn emit_selection(
        &self,
        scope: &mut Scope,
        viewer: Register,
        inputs: SelectionInputs,
    ) -> Option<()> {
        if scope.emitter.continuation() != 0 {
            return None;
        }
        let domain = InspectionDomain {
            region: scope.emitter.register(ValueType::Region),
            objects: scope.emitter.register(ValueType::ObjectSet),
        };
        let selected = scope.emitter.register(ValueType::ObjectSet);
        let viewers = scope.emitter.register(ValueType::PlayerSet);
        search::emit_reveal(scope, selected, viewers);
        let rest = choose_domain::without(scope, domain.objects, selected);
        let maximum = self.selection.maximum;
        // Read characteristics at the reveal. Do not ask about a departed
        // incarnation after the first batch has entered the battlefield.
        let mut batches = Vec::with_capacity(self.steps.len());
        for step in &self.steps {
            let cards = if let Step::Move {
                mask: Some(mask), ..
            } = step
            {
                let types = scope.emitter.constant(i64::from(*mask));
                let cards = scope.emitter.register(ValueType::ObjectSet);
                scope.emitter.push(Operation::Select {
                    out: cards,
                    selector: SelectorKind::ObjectsInSetByCardType,
                    inputs: vec![selected, types],
                    maximum,
                });
                cards
            } else {
                selected
            };
            batches.push(cards);
        }
        for (step, cards) in self.steps.iter().zip(batches) {
            match *step {
                Step::PlaceRest { bottom } => emit_remainder(
                    scope,
                    InspectionDomain {
                        objects: rest,
                        ..domain
                    },
                    self.selection.inspected_count,
                    Remainder::Order {
                        bottom,
                        random: true,
                    },
                )?,
                Step::Move { to, .. } => {
                    let live = scope.emitter.register(ValueType::ObjectSet);
                    scope.emitter.push(Operation::Select {
                        out: live,
                        selector: SelectorKind::ObjectsInSetInRegion,
                        inputs: vec![cards, domain.region],
                        maximum,
                    });
                    search::emit_move(scope, live, maximum, to);
                }
            }
        }
        let first = scope.emitter.register(ValueType::Region).index;
        let prefix = self.selection.prefix_with_inputs(
            viewer,
            viewer,
            selected,
            first,
            Some(domain),
            inputs,
        )?;
        scope
            .emitter
            .require(Capability::CoreAction(ActionKind::InspectLibraryTop));
        search::emit_selection(scope, prefix);
        scope.inspected_library = true;
        Some(())
    }
}

#[test]
fn reveals_reject_aliased_results_and_unrelated_observations() {
    use ir::{CardArrival, CardOrder, MovementDestination, Operation as Op, ResultId, SequenceEnd};
    let seen = |id| ObjectSet::Observed(ResultId(id));
    let in_library = |set| ObjectSet::InZone {
        objects: Box::new(set),
        zone: EventZone::Library,
    };
    let bound = |ids, moved, rest, excluded| {
        let steps = [
            Instruction::Effect {
                result: ResultId(9),
                operation: Op::Move {
                    objects: in_library(seen(moved)),
                    destination: MovementDestination::OwnersHand(CardArrival {
                        counters: vec![],
                        states: vec![],
                    }),
                    qualifiers: vec![],
                },
            },
            Instruction::Effect {
                result: ResultId(10),
                operation: Op::ReorderLibrary {
                    chooser: AbilityController,
                    library_owner: AbilityController,
                    end: SequenceEnd::Bottom,
                    objects: in_library(ObjectSet::Difference {
                        objects: Box::new(seen(rest)),
                        excluding: Box::new(seen(excluded)),
                    }),
                    order: CardOrder::Random,
                },
            },
        ];
        bind(
            ids,
            3,
            &ir::ObjectFilter::Any,
            &Expr::Constant(2),
            &[],
            &steps,
        )
        .is_some()
    };
    assert!(bound([5, 6, 7], 7, 5, 7));
    assert!(!bound([5, 6, 6], 6, 5, 6));
    assert!(!bound([5, 6, 7], 6, 5, 7));
    assert!(!bound([5, 6, 7], 7, 6, 7));
    assert!(!bound([5, 6, 7], 7, 5, 6));
    assert!(!bound([5, 9, 7], 7, 5, 7));
}
