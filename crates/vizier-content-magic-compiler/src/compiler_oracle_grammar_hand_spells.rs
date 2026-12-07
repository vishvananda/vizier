//! Public reveals and private hand choices with an announced player.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::super::{Lowered, Source, actions, discard, single_announced_target};
use super::{bounded_count, first_player, followups, plain_player};

use ir::{EventZone::Hand, Instruction::Effect, ObjectFilter, ObjectSet, Operation, PlayerRef};

pub(super) fn lower(
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    if let Some(lowered) = reveal_for_life(announcement, body, source) {
        return Some(lowered);
    }
    if let Some(primary) = discard::revealed_nonland_spell(announcement, body) {
        return Some(primary);
    }
    let instructions = body.instructions.as_slice();
    if let [prefix @ .., Effect { operation, .. }] = instructions
        && let Some(primary) = discard::revealed_nonland_instructions(announcement, prefix)
    {
        return match operation {
            Operation::Surveil {
                players: ir::PlayerSet::One(PlayerRef::AbilityController),
                amount: ir::Expr::Constant(count),
            } => followups::surveil(primary, bounded_count(*count)?, source),
            _ => followups::keyword(primary, actions::controller_action(operation)?, source),
        };
    }
    if !plain_player(single_announced_target(announcement)?) {
        return None;
    }
    reveal_then(instructions)
        .or_else(|| look_then_discard(instructions))
        .or_else(|| order_on_library(instructions))
}

fn order_on_library(instructions: &[ir::Instruction]) -> Option<Lowered> {
    let [
        Effect {
            result,
            operation:
                Operation::ChooseObjects {
                    player,
                    count: ir::Count::AsManyAsCan(ir::Expr::Constant(count)),
                    objects,
                    constraints,
                },
        },
        Effect {
            operation:
                Operation::Move {
                    objects: ObjectSet::Selected(moved),
                    destination:
                        ir::MovementDestination::Library {
                            position: ir::LibraryPosition::Top,
                            order: ir::MovementOrder::DestinationDefault,
                            arrival,
                        },
                    qualifiers,
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    if !matches!(
        player,
        PlayerRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    ) || !matches!(target_hand(objects)?, ObjectFilter::Any)
        || result.0 != moved.0
        || !constraints.is_empty()
        || !qualifiers.is_empty()
        || !arrival.states.is_empty()
        || !arrival.counters.is_empty()
    {
        return None;
    }
    Some(crate::compiler_ordered_zones::order_target_hand_cards(
        bounded_count(*count)?,
    ))
}

fn reveal_for_life(
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{Expr, ObjectKind, PlayerRef::AbilityController, PlayerSet::One, ZoneScope};
    if !super::unannounced(announcement) {
        return None;
    }
    let [
        Effect {
            result,
            operation:
                Operation::ChooseObjects {
                    player: AbilityController,
                    count: ir::Count::AnyNumber,
                    constraints,
                    objects:
                        ObjectSet::Zone {
                            kind: ObjectKind::Card,
                            filter: ObjectFilter::Any,
                            scope:
                                ZoneScope::Players {
                                    zone: Hand,
                                    players: One(AbilityController),
                                },
                        },
                },
        },
        Effect {
            operation:
                Operation::Reveal {
                    objects: ObjectSet::Selected(revealed),
                },
            ..
        },
        Effect {
            operation:
                Operation::GainLife {
                    players: One(AbilityController),
                    amount: Expr::Multiply(left, right),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let ((Expr::Constant(amount), Expr::CountManaSymbols { colors, objects })
    | (Expr::CountManaSymbols { colors, objects }, Expr::Constant(amount))) =
        (left.as_ref(), right.as_ref())
    else {
        return None;
    };
    let [color] = colors.as_slice() else {
        return None;
    };
    let color = super::super::color(color)?;
    if result.0 != revealed.0
        || !constraints.is_empty()
        || *amount <= 0
        || color == crate::ManaColor::Colorless
        || !matches!(objects.as_ref(), ObjectSet::Selected(selected) if selected.0 == result.0)
    {
        return None;
    }
    Some((
        crate::compiler_chroma_reveal::reveal_and_gain(color, *amount)?,
        "spell.chroma_reveal",
        if source
            .clause
            .is_some_and(|clause| clause.starts_with("Chroma — "))
        {
            "chroma.reveal"
        } else {
            "mana_symbols.reveal"
        },
    ))
}

fn reveal_then(instructions: &[ir::Instruction]) -> Option<Lowered> {
    let [
        Effect {
            operation: Operation::Reveal { objects },
            ..
        },
        Effect { operation, .. },
    ] = instructions
    else {
        return None;
    };
    if !matches!(target_hand(objects)?, ObjectFilter::Any) {
        return None;
    }
    match operation {
        Operation::DiscardObjects { objects }
            if matches!(target_hand(objects)?,
            ObjectFilter::Not(ty) if matches!(ty.as_ref(), ObjectFilter::CardType(CardType::Land))) =>
        {
            Some(crate::compiler_object_set_move::reveal_and_discard_nonlands())
        }
        Operation::DealDamage {
            source: ir::ObjectRef::Source,
            recipients: ir::Recipients::Players(players),
            amount: ir::Expr::CountObjects(objects),
            preventable: true,
            rider: None,
            additional: additional_damage,
        } if additional_damage.is_empty()
            && first_player(players)
            && matches!(
                target_hand(objects)?,
                ObjectFilter::Color(ir::ManaColor::White)
            ) =>
        {
            Some(crate::compiler_damage::reveal_hand_white_damage())
        }
        _ => None,
    }
}

fn look_then_discard(instructions: &[ir::Instruction]) -> Option<Lowered> {
    let [
        Effect {
            result: look,
            operation:
                Operation::LookAt {
                    player: PlayerRef::AbilityController,
                    objects: hand,
                },
        },
        Effect {
            result: choice,
            operation:
                Operation::ChooseObjects {
                    player: PlayerRef::AbilityController,
                    objects:
                        ObjectSet::Matching {
                            objects,
                            filter: ObjectFilter::OwnedBy(owners),
                        },
                    count: ir::Count::AsManyAsCan(count),
                    constraints,
                },
        },
        Effect {
            operation:
                Operation::DiscardObjects {
                    objects: ObjectSet::Selected(discarded),
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    if !matches!(target_hand(hand)?, ObjectFilter::Any)
        || !matches!(objects.as_ref(), ObjectSet::InZone { objects, zone: Hand }
            if matches!(objects.as_ref(), ObjectSet::Observed(observed) if observed.0 == look.0))
        || !first_player(owners)
        || !constraints.is_empty()
        || choice.0 != discarded.0
    {
        return None;
    }
    let count = match count {
        ir::Expr::AnnouncedX => crate::NumberExpr::Variable(crate::NumberVariable::ChosenX),
        ir::Expr::Constant(count) => crate::NumberExpr::Constant(i64::from(bounded_count(*count)?)),
        _ => return None,
    };
    Some(crate::compiler_discard::look_and_choose_discard(count))
}

fn target_hand(objects: &ObjectSet) -> Option<&ObjectFilter> {
    let ObjectSet::Zone {
        scope: ir::ZoneScope::Players {
            zone: Hand,
            players,
        },
        kind: ir::ObjectKind::Card,
        filter,
    } = objects
    else {
        return None;
    };
    first_player(players).then_some(filter)
}
