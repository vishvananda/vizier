//! "Sacrifices a creature and a planeswalker": each player chooses the
//! permanents that stand for the descriptions, and all are sacrificed at once
//! (rules 101.4, 608.2d, 608.2e and 701.21a). A permanent stands for one
//! description, so a player chooses as many of their permanents as can each
//! stand for one of its own.
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, ChoosingPlayers, MAXIMUM_BOUNDED_ITEMS,
    MAXIMUM_DESCRIPTIONS, Operation, Register, SELECTED_OBJECTS_CAPTURE, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::operation::{apply, sacrifice};
use super::{each_player_choice, filter, objects, players, union_sets};
use vizier_rules::ObjectPredicate;

/// The players who sacrifice.
enum Choosers {
    /// One player, who is asked about their own permanents only.
    One(ir::PlayerRef),
    /// The players of this relation, asked in turn order.
    Each(ChoosingPlayers),
}

/// One "sacrifices N such permanents" of the instruction.
struct Description<'a> {
    objects: &'a ir::ObjectSet,
    count: usize,
}

/// The players and the descriptions, when each operation is a sacrifice of a
/// fixed number of described permanents by the same players. `binding` is the
/// player of a loop and the players that it visits.
fn read<'a>(
    operations: &'a [ir::Operation],
    binding: Option<(&ir::PlayerSet, u32)>,
) -> Option<(&'a ir::PlayerSet, Choosers, Vec<Description<'a>>)> {
    let mut shared: Option<&ir::PlayerSet> = None;
    let mut descriptions = Vec::with_capacity(operations.len());
    let mut slots = 0_usize;
    for operation in operations {
        let ir::Operation::Sacrifice {
            players,
            objects,
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(count))),
        } = operation
        else {
            return None;
        };
        if !players::same_set(shared.get_or_insert(players), players) {
            return None;
        }
        let ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            ..
        } = objects
        else {
            return None;
        };
        let count = usize::try_from(*count).ok().filter(|count| *count > 0)?;
        slots = slots.checked_add(count)?;
        if slots > MAXIMUM_DESCRIPTIONS {
            return None;
        }
        descriptions.push(Description { objects, count });
    }
    let players = shared?;
    let choosers = match binding {
        Some((domain, binding)) => {
            if !matches!(players, ir::PlayerSet::One(ir::PlayerRef::Bound(id)) if id.0 == binding) {
                return None;
            }
            Choosers::Each(each_player_choice::choosing_players(domain)?)
        }
        None => {
            if let ir::PlayerSet::One(player) = players {
                Choosers::One(player.clone())
            } else {
                let other = players;
                Choosers::Each(each_player_choice::choosing_players(other)?)
            }
        }
    };
    (descriptions.len() > 1).then_some((players, choosers, descriptions))
}

/// `None` is another instruction. Work: one scan of the battlefield for each
/// description, and one matching for each player.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    operations: &[ir::Operation],
    binding: Option<(&ir::PlayerSet, u32)>,
) -> Option<Lowered<()>> {
    let (named, choosers, descriptions) = read(operations, binding)?;
    Some(
        sacrifice::may_choose_jointly(lowering, scope, operation, named)
            .and_then(|()| emit(lowering, scope, operation, choosers, &descriptions)),
    )
}

fn emit(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    choosers: Choosers,
    descriptions: &[Description<'_>],
) -> Lowered<()> {
    let (chooser, group, named) = match choosers {
        Choosers::One(player) => {
            let player = lowering.field("players", |lowering| {
                players::lower_player(lowering, scope, &player)
            })?;
            (player, ChoosingPlayers::All, Some(player))
        }
        Choosers::Each(group) => (scope.controller(), group, None),
    };
    let mut slots = Vec::new();
    let mut candidates = None;
    for description in descriptions {
        let (matching, maximum) = sacrifice::sacrificed_set(lowering, scope, description.objects)?;
        // Rule 701.21a. A player sacrifices only a permanent they control.
        let matching = match named {
            Some(player) => {
                let controlled = filter::Filter {
                    predicate: Some(ObjectPredicate::ControlledBy(0)),
                    inputs: vec![filter::Input::Register(player)],
                    zone: None,
                };
                objects::select_matching(lowering, scope, matching, maximum, controlled)?
            }
            None => matching,
        };
        slots.extend(std::iter::repeat_n(matching, description.count));
        candidates = Some(match candidates {
            Some(all) => union_sets::pair(scope, all, matching),
            None => matching,
        });
    }
    let Some(candidates) = candidates else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("sacrifice without a description"),
        ));
    };
    let chosen = choose(scope, chooser, group, candidates, slots);
    apply(
        scope,
        ActionKind::BatchSacrifice,
        vec![chosen],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

/// The joint choice of the permanents that stand for the descriptions.
fn choose(
    scope: &mut Scope,
    chooser: Register,
    choosers: ChoosingPlayers,
    candidates: Register,
    descriptions: Vec<Register>,
) -> Register {
    let relation = scope.emitter.constant(choosers.operand());
    // No player chooses more than one object for each description.
    let most = scope
        .emitter
        .constant(i64::try_from(descriptions.len()).unwrap_or(i64::MAX));
    let none = scope.emitter.constant(0);
    let mut inputs = vec![chooser, relation, candidates, none, most, none];
    inputs.extend(descriptions);
    apply(
        scope,
        ActionKind::PlayersObjectSelection,
        inputs,
        MAXIMUM_BOUNDED_ITEMS,
    );
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.capture(CaptureSpec {
        tag: SELECTED_OBJECTS_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    scope.emitter.push(Operation::LoadCapture {
        out,
        capture_tag: SELECTED_OBJECTS_CAPTURE,
    });
    out
}
