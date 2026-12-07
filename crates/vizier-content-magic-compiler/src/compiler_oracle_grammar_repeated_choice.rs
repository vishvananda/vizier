//! Lower optional mana payments that repeat a choice without reusing objects.

use oracle_ir_grammar::model::ir::{
    self, ChoiceCount, CostPart, EarlierObjects, EventZone, Expr, Instruction::Effect, ManaSymbol,
    MovementDestination, ObjectFilter, ObjectKind, ObjectRef, ObjectSet, Operand, Operation,
    PlayerRef, PlayerSet, ZoneScope,
};

use super::{Lowered, first_player, single_announced_target};

pub(super) fn opponent_graveyard(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let target = single_announced_target(announcement)?;
    if !matches!(target.kind, ir::TargetKind::Player)
        || !matches!(target.filter, ObjectFilter::Any)
        || !matches!(
            target.players,
            Some(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
        )
    {
        return None;
    }
    let [
        ir::Instruction::Repeatable(repeated),
        Effect {
            operation:
                Operation::Move {
                    objects:
                        ObjectSet::One(ObjectRef::Earlier {
                            what: EarlierObjects::Selected,
                            by: None,
                        }),
                    destination: MovementDestination::OwnersHand(arrival),
                    qualifiers,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !qualifiers.is_empty() || !arrival.counters.is_empty() || !arrival.states.is_empty() {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::ChooseValue {
                    kind: ir::ValueKind::Object,
                    terms,
                    choosers,
                },
            ..
        },
        Effect {
            result,
            operation:
                Operation::PayCost {
                    cost,
                    player: PlayerRef::AbilityController,
                    optional: true,
                },
        },
        ir::Instruction::If {
            condition: ir::Condition::PaymentChosen(paid),
            then,
            otherwise,
        },
    ] = repeated.instructions.as_slice()
    else {
        return None;
    };
    if paid.0 != result.0
        || !otherwise.instructions.is_empty()
        || !matches!(
            then.instructions.as_slice(),
            [Effect {
                operation: Operation::RepeatProcess,
                ..
            }]
        )
        || !first_player(choosers)
        || !matches!(terms.count, ChoiceCount::Exactly(Expr::Constant(1)))
        || !terms.except.is_empty()
        || !terms.unchosen
        || terms.secret
        || terms.random
        || terms.ordered
    {
        return None;
    }
    let [
        Operand::Objects(ObjectSet::Zone {
            kind: ObjectKind::Card,
            scope:
                ZoneScope::Players {
                    players,
                    zone: EventZone::Graveyard,
                },
            filter: ObjectFilter::Any,
        }),
    ] = terms.options.as_slice()
    else {
        return None;
    };
    if !matches!(players, PlayerSet::One(PlayerRef::AbilityController)) {
        return None;
    }
    let [CostPart::Mana(symbols)] = cost.parts.as_slice() else {
        return None;
    };
    let Some(ManaSymbol::Color(color)) = symbols.first() else {
        return None;
    };
    if !symbols
        .iter()
        .all(|symbol| matches!(symbol, ManaSymbol::Color(other) if other == color))
    {
        return None;
    }
    let kind = super::super::player_rules::mana_kind(color)?;
    Some(
        crate::compiler_ordered_zones::repeated_opponent_graveyard_card(
            kind,
            symbols.len().try_into().ok()?,
        ),
    )
}
