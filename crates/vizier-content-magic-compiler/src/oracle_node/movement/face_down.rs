//! Exile face down by a resolving instruction (rules 406.3 and 406.3a). Each
//! card is a new object with no characteristics. One move with a result takes
//! the whole set, and its last operand names the player who may look at the
//! cards, or `false` when no player may. The engine writes the record of the
//! ability that moved them (rule 607.2a).
//!
//! The work is constant here; the engine visits each moved card once.

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::{CreatureType, LandType};
use vizier_rules::{ActionKind, Capability, Operation, RegionKind, Register};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::objects::Objects;
use super::arrival::constant_bool;
use super::resolve_region;

/// Whether this destination is exile with the card face down and nothing else.
pub(in super::super) fn destination(destination: &ir::MovementDestination) -> bool {
    let ir::MovementDestination::Exile {
        visibility,
        arrival,
    } = destination
    else {
        return false;
    };
    if !arrival.counters.is_empty() {
        return false;
    }
    match (visibility, arrival.states.as_slice()) {
        (ir::ExileVisibility::FaceDown, [] | [ir::ExileState::FaceDown])
        | (ir::ExileVisibility::FaceUp, [ir::ExileState::FaceDown]) => true,
        (ir::ExileVisibility::FaceDown | ir::ExileVisibility::FaceUp, _) => false,
    }
}

/// The same instruction can define a face-down creature on entry or
/// when turning a permanent face down in place (rule 708.2a).
pub(in super::super) fn creature_profile(
    creature: &ir::FaceDownAs,
) -> Option<vizier_rules::FaceDownCreature> {
    use vizier_rules::FaceDownCreature;
    match creature {
        ir::FaceDownAs {
            power: ir::Expr::Constant(2),
            toughness: ir::Expr::Constant(2),
            creature_type: Some(CreatureType::Cyberman),
            artifact: true,
        } => Some(FaceDownCreature::Cyberman),
        ir::FaceDownAs {
            power: ir::Expr::Constant(5),
            toughness: ir::Expr::Constant(5),
            creature_type: None,
            artifact: true,
        } => Some(FaceDownCreature::FiveFiveArtifact),
        ir::FaceDownAs {
            power: ir::Expr::Constant(2),
            toughness: ir::Expr::Constant(2),
            creature_type: None,
            artifact: false,
        } => Some(FaceDownCreature::Plain),
        _ => None,
    }
}

/// The face-down profile that the arrival states name.
fn profile(states: &[ir::BattlefieldState]) -> Option<i64> {
    use ir::BattlefieldState as State;
    match states {
        [State::FaceDown] => Some(vizier_rules::FACE_DOWN_PLAIN),
        [State::FaceDownAs(creature)] => Some(creature_profile(creature)?.tag()),
        [State::FaceDownLand(LandType::Forest)] => Some(vizier_rules::FACE_DOWN_FOREST_LAND),
        _ => None,
    }
}

/// Put `objects` onto the battlefield face down, under the control of the
/// controller of the effect or of each card's owner (rule 708.2a).
pub(super) fn enter(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &Objects,
    node: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    let ir::MovementDestination::Battlefield {
        controller,
        arrival,
    } = node
    else {
        return None;
    };
    let profile = profile(&arrival.states)?;
    if arrival.controller.is_some() || !arrival.counters.is_empty() {
        return None;
    }
    let under_owner = super::arrival::under_owner(controller)?;
    let (set, bound) = match objects {
        Objects::Set(set, bound) => (Some(*set), *bound),
        Objects::One(object) => {
            let set = super::super::objects::singleton(scope, *object);
            if set.is_some() {
                scope.emitter.mark_departure(*object);
            }
            (set, 1)
        }
    };
    let Some(set) = set else {
        return Some(Err(lowering.refuse(
            "MovementDestination",
            node,
            NodeCapability::Engine("face down entry of this object"),
        )));
    };
    let controller = scope.controller();
    let profile = scope.emitter.constant(profile);
    let tapped = constant_bool(scope, arrival.tapped);
    scope.emitter.require(Capability::ZoneMoveProposal);
    let mut inputs = vec![set, controller, profile, tapped];
    if under_owner {
        inputs.push(constant_bool(scope, true));
    }
    super::super::operation::apply(scope, ActionKind::ManifestCards, inputs, bound);
    Some(Ok(()))
}

/// Whether the controller looked at hidden cards earlier in this program.
fn looked(scope: &Scope) -> bool {
    [
        ActionKind::InspectHand,
        ActionKind::InspectLibraryTop,
        ActionKind::InspectObject,
        ActionKind::SearchRegion,
    ]
    .into_iter()
    .any(|kind| scope.emitter.requires(Capability::CoreAction(kind)))
}

/// "Look at the exiled cards" after the controller exiled cards of their own
/// hand face down: the move lets them look while the cards stay there (rule
/// 406.3a), and they saw each card as they chose it.
pub(in super::super) fn look_at_exiled(scope: &mut Scope, objects: &ir::ObjectSet) -> bool {
    let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::After,
    } = objects
    else {
        return false;
    };
    let Some(moved) = scope.face_down_moves.get(&result.0).copied() else {
        return false;
    };
    let controller = scope.controller();
    moved.from_own_hand && scope.emitter.set_exile_viewer(moved.arrivals, controller)
}

/// The cards that one move of this program exiled face down.
#[derive(Debug, Clone, Copy)]
pub(in super::super) struct FaceDownMove {
    pub arrivals: Register,
    /// Whether the controller may look at them.
    pub seen: bool,
    /// The move took at most one card, so "the exiled card" names it.
    pub one: bool,
    /// The controller chose the cards among those of their own hand.
    pub from_own_hand: bool,
}

/// Exile `objects` face down at once.
pub(super) fn exile(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &Objects,
    node: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    if !destination(node) {
        return None;
    }
    let one = matches!(objects, Objects::One(_) | Objects::Set(_, 1));
    let set = match objects {
        Objects::Set(set, _) => Some(*set),
        Objects::One(object) => {
            let set = super::super::objects::singleton(scope, *object);
            if set.is_some() {
                scope.emitter.mark_departure(*object);
            }
            set
        }
    };
    let region = resolve_region(scope, RegionKind::Exile, None);
    let controller = scope.controller();
    let from_own_hand = set.is_some_and(|set| {
        scope.selections.iter().any(|(choice, (register, _))| {
            *register == set
                && scope.own_pile_choices.contains(choice)
                && scope.selection_origins.get(choice)
                    == Some(&super::super::return_after::Origin::Hand)
        })
    });
    // A player who looked in this resolution keeps what they know. A search
    // stores no knowledge of its cards, so the move names the searcher.
    let searched = set.is_some_and(|set| super::super::card_sets::found_by_controller(scope, set));
    let seen = searched || looked(scope);
    let viewer = if searched {
        controller
    } else {
        constant_bool(scope, seen)
    };
    let moved = set.and_then(|set| scope.emitter.move_arrivals(set, region, controller, None));
    let Some((operations, arrivals)) = moved else {
        return Some(Err(lowering.refuse(
            "MovementDestination",
            node,
            NodeCapability::Engine("face down exile of this object"),
        )));
    };
    for mut operation in operations {
        if let Operation::ProposeEventWithResult { inputs, .. } = &mut operation {
            inputs.push(viewer);
        }
        scope.emitter.push(operation);
    }
    if let Some(result) = scope.result {
        scope.face_down_moves.insert(
            result,
            FaceDownMove {
                arrivals,
                seen,
                one,
                from_own_hand,
            },
        );
        // A later or a delayed instruction moves the same new objects
        // (rules 400.7 and 603.7c).
        scope
            .transitions_after
            .insert(result, (arrivals, vizier_rules::MAXIMUM_BOUNDED_ITEMS));
    }
    Some(Ok(()))
}

/// A resolving effect may define a foretell cost for a card without that
/// keyword (702.143). Bind only the immediate, single arrival from the
/// controller's own hand. No intervening instruction may observe the card
/// before it becomes foretold, and no branch may change another's move.
pub(in super::super) fn foretell(
    scope: &mut Scope,
    subject: &ir::EffectSubject,
    effects: &[ir::Operand],
) -> bool {
    let ir::EffectSubject::Objects(ir::ObjectSet::One(ir::ObjectRef::Result {
        result,
        index: 0,
        phase: ir::ObjectPhase::After,
    })) = subject
    else {
        return false;
    };
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = effects
    else {
        return false;
    };
    if family != "ExiledCardEffect" || form != "IsForetoldForCost" {
        return false;
    }
    let [ir::Operand::Cost(cost)] = operands.as_slice() else {
        return false;
    };
    let [
        ir::CostPart::ManaCostReduced {
            object: None,
            reduction,
        },
    ] = cost.parts.as_slice()
    else {
        return false;
    };
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = reduction.as_ref()
    else {
        return false;
    };
    if family != "CostReductionSymbol"
        || form != "CostReduceGeneric"
        || !matches!(operands.as_slice(), [ir::Operand::Integer(2)])
    {
        return false;
    }
    let Some(moved) = scope.face_down_moves.get_mut(&result.0) else {
        return false;
    };
    let [
        ..,
        Operation::ProposeEventWithResult {
            kind: vizier_rules::ProposalKind::ZoneMove,
            inputs,
            ..
        },
        Operation::LoadCapture { out, .. },
    ] = scope.emitter.current_block()
    else {
        return false;
    };
    if *out != moved.arrivals
        || !moved.one
        || inputs.len() != 6
        || !scope.own_pile_choices.iter().any(|choice| {
            scope.selection_origins.get(choice) == Some(&super::super::return_after::Origin::Hand)
                && scope.selections.get(choice) == Some(&(inputs[0], 1))
        })
    {
        return false;
    }
    let amount = scope.emitter.register(vizier_rules::ValueType::Int);
    scope.emitter.push_prelude(Operation::ConstInt {
        out: amount,
        value: 2,
    });
    moved.seen = true;
    scope.emitter.set_exile_viewer(moved.arrivals, amount)
}

/// "The exiled card" that the controller knows, read where it arrived (rules
/// 400.7j and 406.3a). The move took at most one card. `None` is another set.
pub(in super::super) fn exiled_card(
    scope: &Scope,
    objects: &ir::ObjectSet,
) -> Option<ir::ObjectSet> {
    if let ir::ObjectSet::InZone { objects, zone } = objects {
        let inner = exiled_card(scope, objects)?;
        return matches!(zone, ir::EventZone::Exile).then(|| ir::ObjectSet::InZone {
            objects: Box::new(inner),
            zone: zone.clone(),
        });
    }
    let ir::ObjectSet::One(ir::ObjectRef::Result {
        result,
        phase: ir::ObjectPhase::After,
        index: 0,
    }) = objects
    else {
        return None;
    };
    scope
        .face_down_moves
        .get(&result.0)
        .filter(|moved| moved.seen && moved.one)?;
    Some(ir::ObjectSet::Transition {
        result: result.clone(),
        phase: ir::ObjectPhase::After,
    })
}

/// "You may look at that card for as long as it remains exiled", alone or
/// alongside other rules of the same effect ("look at and play"): the
/// permission is part of the move that made the card face down (rule 406.3a),
/// and the knowledge ends when the card leaves exile. Returns `None` when
/// no change is a look permission of a face-down exile of this program.
pub(in super::super) fn take_look_permissions(
    scope: &mut Scope,
    affected: &ir::EffectSubjects,
    changes: &[ir::Change],
    duration: &ir::Duration,
) -> Option<Vec<ir::Change>> {
    let ir::EffectSubjects::Players(players) = affected else {
        return None;
    };
    if !super::super::players::is_controller(players) {
        return None;
    }
    let mut took = false;
    let mut rest = Vec::with_capacity(changes.len());
    for change in changes {
        if grant_look(scope, change, duration) {
            took = true;
        } else {
            rest.push(change.clone());
        }
    }
    took.then_some(rest)
}

fn grant_look(scope: &mut Scope, change: &ir::Change, duration: &ir::Duration) -> bool {
    let ir::Change::PlayerRule(ir::PlayerRule::Visibility {
        objects,
        audience: ir::VisibilityAudience::AffectedPlayer,
    }) = change
    else {
        return false;
    };
    let Some(result) = moved_result(objects) else {
        return false;
    };
    // A player who was once allowed to look may continue to look until the
    // card leaves exile (rule 406.3), so a permission for this turn gives the
    // same knowledge.
    let lasting = if matches!(duration, ir::Duration::EndOfTurn) {
        true
    } else if let ir::Duration::WhileExiled(object) = duration {
        object_result(object) == Some(result)
    } else if let ir::Duration::WhileAnyExiled(set) = duration {
        moved_result(set) == Some(result)
    } else {
        false
    };
    let Some(moved) = scope.face_down_moves.get(&result).copied() else {
        return false;
    };
    if !lasting {
        return false;
    }
    let controller = scope.controller();
    let set = scope.emitter.set_exile_viewer(moved.arrivals, controller);
    if set {
        scope.face_down_moves.insert(
            result,
            FaceDownMove {
                seen: true,
                ..moved
            },
        );
    }
    set
}

fn object_result(object: &ir::ObjectRef) -> Option<u32> {
    if let ir::ObjectRef::Result { result, .. } = object {
        Some(result.0)
    } else {
        None
    }
}

fn moved_result(objects: &ir::ObjectSet) -> Option<u32> {
    if let ir::ObjectSet::Transition { result, .. } = objects {
        Some(result.0)
    } else if let ir::ObjectSet::One(object) = objects {
        object_result(object)
    } else {
        None
    }
}
