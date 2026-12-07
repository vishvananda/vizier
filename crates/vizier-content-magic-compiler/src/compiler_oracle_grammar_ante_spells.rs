//! Ante spell programs with explicit player and collection bindings.

use oracle_ir_grammar::model::ir::{
    Announcement, Condition, CostPart, EventZone, ExchangeKind, Expr, Instruction,
    MovementDestination, ObjectFilter, ObjectKind, ObjectRef, ObjectSet, Operand, Operation,
    PlayerRef, PlayerSet, Program, SequenceEnd, TargetSlot, ZoneScope,
};

use super::super::{Lowered, single_operation, single_target, target_domain, unannounced};
use crate::{
    EffectSpec, TargetSpecPredicate,
    ability_spec::{one, spell_effects},
};

pub(super) fn lower(announcement: &Announcement, body: &Program) -> Option<Lowered> {
    if !unannounced(announcement) {
        return exchange_target_ante(announcement, body);
    }
    let (effect, syntax, mechanic) = discard_ante_draw(&body.instructions)
        .or_else(|| each_player_antes(&body.instructions))
        .or_else(|| each_player_may_ante_then_set_life(&body.instructions))?;
    Some((
        spell_effects(Vec::new(), vec![effect], None),
        syntax,
        mechanic,
    ))
}

fn exchange_target_ante(announcement: &Announcement, body: &Program) -> Option<Lowered> {
    let target = single_target(announcement)?;
    if !target_domain(target, &ObjectKind::Card, EventZone::Ante)
        || !matches!(target.filter, ObjectFilter::Any)
    {
        return None;
    }
    let Operation::Exchange {
        kind: ExchangeKind::Ante,
        first,
        second,
        until: None,
    } = single_operation(body)?
    else {
        return None;
    };
    let (
        Operand::Object(ObjectRef::Target {
            slot: TargetSlot(0),
            index: 0,
        }),
        Operand::Objects(library),
    ) = (first.as_ref(), second.as_ref())
    else {
        return None;
    };
    if !top_library_card(library, &PlayerRef::AbilityController) {
        return None;
    }
    Some((
        spell_effects(
            vec![one(TargetSpecPredicate::AnteCard)],
            vec![EffectSpec::AnteExchangeTargetWithLibraryTop],
            None,
        ),
        "ante.ownership_and_library_exchange",
        "ante.exchange",
    ))
}

fn discard_ante_draw(
    instructions: &[Instruction],
) -> Option<(EffectSpec, &'static str, &'static str)> {
    let [
        Instruction::Effect {
            operation:
                Operation::Discard {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: Expr::CountObjects(hand),
                    random: false,
                },
            ..
        },
        Instruction::Effect {
            operation: ante, ..
        },
        Instruction::Effect {
            operation:
                Operation::Draw {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: Expr::Constant(7),
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    (whole_zone(hand, &EventZone::Hand, &PlayerRef::AbilityController)
        && ante_top_card(ante, &PlayerRef::AbilityController))
    .then_some((
        EffectSpec::AnteDiscardHandDrawSeven,
        "ante.discard_hand_ante_top_draw_seven",
        "ante.contract",
    ))
}

fn each_player_antes(
    instructions: &[Instruction],
) -> Option<(EffectSpec, &'static str, &'static str)> {
    let [
        Instruction::ForEachPlayer {
            players: PlayerSet::All,
            binding,
            starting_with: None,
            in_chosen_direction: false,
            body,
        },
    ] = instructions
    else {
        return None;
    };
    ante_top_card(single_operation(body)?, &PlayerRef::Bound(binding.clone())).then_some((
        EffectSpec::AnteEachPlayerTopCard {
            life_total_after_ante: None,
        },
        "ante.each_player_top_card",
        "ante.each_player",
    ))
}

fn each_player_may_ante_then_set_life(
    instructions: &[Instruction],
) -> Option<(EffectSpec, &'static str, &'static str)> {
    let [
        Instruction::ForEachPlayer {
            players: PlayerSet::All,
            binding: offered,
            starting_with: None,
            in_chosen_direction: false,
            body: payments,
        },
        Instruction::ForEachPlayer {
            players:
                PlayerSet::Matching {
                    binding: matched,
                    condition,
                },
            binding: settled,
            starting_with: None,
            in_chosen_direction: false,
            body: payoff,
        },
    ] = instructions
    else {
        return None;
    };
    let [
        Instruction::Effect {
            operation:
                Operation::PayCost {
                    player,
                    cost,
                    optional: true,
                },
            result: receipt,
        },
    ] = payments.instructions.as_slice()
    else {
        return None;
    };
    let [
        CostPart::PlayerAction {
            player: actor,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let Operation::SetLifeTotal {
        players: PlayerSet::One(PlayerRef::Bound(recipient)),
        amount: Expr::Constant(total),
    } = single_operation(payoff)?
    else {
        return None;
    };
    let payer = PlayerRef::Bound(offered.clone());
    if *total < 0
        || recipient.0 != settled.0
        || !same_player(player, &payer)
        || !same_player(actor, &payer)
        || !ante_top_card(single_operation(body)?, &payer)
        || !matches!(condition.as_ref(), Condition::PlayerPaymentChosen {
            player: PlayerRef::Bound(chosen), result,
        } if chosen.0 == matched.0 && result.0 == receipt.0)
    {
        return None;
    }
    Some((
        EffectSpec::AnteEachPlayerTopCard {
            life_total_after_ante: Some(*total),
        },
        "spell.each_player_may_ante_top_card_set_life",
        "ante.each_player_may_top_card_set_life",
    ))
}

pub(in super::super) fn ante_top_card(operation: &Operation, player: &PlayerRef) -> bool {
    let Operation::Move {
        objects,
        destination: MovementDestination::Ante(arrival),
        qualifiers,
    } = operation
    else {
        return false;
    };
    arrival.counters.is_empty()
        && arrival.states.is_empty()
        && qualifiers.is_empty()
        && top_library_card(objects, player)
}

fn top_library_card(objects: &ObjectSet, player: &PlayerRef) -> bool {
    matches!(objects, ObjectSet::Take {
        objects, count: Expr::Constant(1), from: SequenceEnd::Top,
    } if whole_zone(objects, &EventZone::Library, player))
}

fn whole_zone(objects: &ObjectSet, zone: &EventZone, player: &PlayerRef) -> bool {
    matches!(objects, ObjectSet::Zone {
        kind: ObjectKind::Card,
        filter: ObjectFilter::Any,
        scope: ZoneScope::Players { zone: actual, players: PlayerSet::One(owner) },
    } if actual == zone && same_player(owner, player))
}

fn same_player(left: &PlayerRef, right: &PlayerRef) -> bool {
    match (left, right) {
        (PlayerRef::AbilityController, PlayerRef::AbilityController) => true,
        (PlayerRef::Bound(left), PlayerRef::Bound(right)) => left.0 == right.0,
        (
            PlayerRef::Target {
                slot: left,
                index: a,
            },
            PlayerRef::Target {
                slot: right,
                index: b,
            },
        ) => left.0 == right.0 && a == b,
        _ => false,
    }
}
