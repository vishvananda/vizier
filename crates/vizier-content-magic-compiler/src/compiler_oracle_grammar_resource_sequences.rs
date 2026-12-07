//! Shared all-player effect phases, with each quantity bound to its player.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::super::{Lowered, single_operation, target_move, unannounced};
use crate::PermanentType;
use ir::{Expr, Instruction, ObjectFilter as Filter, ObjectSet, Operation};

pub(super) fn lower(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    unannounced(announcement).then_some(())?;
    match body.instructions.as_slice() {
        [lands, hand, creatures]
            if equalize_permanents(lands, PermanentType::Land)
                && equalize_hand(hand)
                && equalize_permanents(creatures, PermanentType::Creature) =>
        {
            Some(crate::compiler_equalization::equalize_lands_hands_creatures())
        }
        [life, hand, creatures, lands] => {
            let divisor = fractional_life(life)?;
            (fractional_hand(hand, divisor)
                && fractional_permanents(creatures, PermanentType::Creature, divisor)
                && fractional_permanents(lands, PermanentType::Land, divisor))
            .then(|| crate::compiler_discard::fractional_resource_sequence(divisor))
        }
        [discard, choose, sacrifice] => discard_and_sacrifice_distinct(discard, choose, sacrifice),
        [choice, effect] => land_destruction_after_allocated_payments(choice, effect)
            .or_else(|| optional_discard_damage(choice, effect)),
        _ => None,
    }
}

fn discard_and_sacrifice_distinct(
    discard: &Instruction,
    choose: &Instruction,
    sacrifice: &Instruction,
) -> Option<Lowered> {
    use vizier_rules::ResourcePaymentKind as Kind;

    use ir::{Count, EventZone, Instruction::Effect, ObjectKind, PlayerRef::AbilityController};
    use ir::{PlayerSet::One, SelectionConstraint::OneForEach, ZoneScope::Shared};

    let (
        Effect {
            operation:
                Operation::Discard {
                    players: One(AbilityController),
                    amount: Expr::Constant(1),
                    random: false,
                },
            ..
        },
        Effect {
            result: choice,
            operation:
                Operation::ChooseObjects {
                    player: AbilityController,
                    objects:
                        ObjectSet::Zone {
                            scope: Shared(EventZone::Battlefield),
                            kind: ObjectKind::Permanent,
                            filter: Filter::ControlledBy(One(AbilityController)),
                        },
                    count: Count::AsManyAsCan(Expr::Constant(3)),
                    constraints,
                },
        },
        Effect {
            operation:
                Operation::Sacrifice {
                    players: One(AbilityController),
                    objects: ObjectSet::Selected(selected),
                    choose: None,
                },
            ..
        },
    ) = (discard, choose, sacrifice)
    else {
        return None;
    };
    let [OneForEach(filters)] = constraints.as_slice() else {
        return None;
    };
    if choice.0 != selected.0 || !super::super::payment::artifact_creature_land(filters) {
        return None;
    }
    Some(crate::compiler_resource_payment::payment_spell(
        [Kind::DiscardCard, Kind::SacrificeArtifactCreatureAndLand]
            .into_iter()
            .map(|resource| {
                crate::EffectSpec::Primitive(crate::EffectPrimitive::ResourcePayment {
                    resource,
                    life_loss: 0,
                    optional: false,
                    recipient: crate::EffectRecipient::AbilityController,
                })
            })
            .collect(),
    ))
}

fn land_destruction_after_allocated_payments(
    choice: &Instruction,
    effect: &Instruction,
) -> Option<Lowered> {
    let Instruction::Effect {
        operation:
            Operation::AllocateObjectPayments {
                players: ir::PlayerSet::All,
                objects,
                cost,
                controllers_only: false,
            },
        result: receipt,
    } = choice
    else {
        return None;
    };
    if !matches!(
        objects.battlefield_filter(),
        Some(Filter::CardType(CardType::Land))
    ) {
        return None;
    }
    let [ir::CostPart::Life(Expr::Constant(life))] = cost.parts.as_slice() else {
        return None;
    };
    let Instruction::Effect {
        operation:
            Operation::Destroy {
                objects: ObjectSet::Unpaid(unpaid),
                regeneration: true,
            },
        ..
    } = effect
    else {
        return None;
    };
    if receipt.0 != unpaid.0 || *life <= 0 {
        return None;
    }
    Some(
        crate::compiler_destruction::destroy_lands_unless_any_player_pays_life(
            u16::try_from(*life).ok()?,
        ),
    )
}

fn player_phase(instruction: &Instruction) -> Option<(u32, &Operation)> {
    let (binding, body) = all_player_phase(instruction)?;
    Some((binding, single_operation(body)?))
}

fn all_player_phase(instruction: &Instruction) -> Option<(u32, &ir::Program)> {
    let Instruction::ForEachPlayer {
        players: ir::PlayerSet::All,
        binding,
        starting_with: None,
        in_chosen_direction: false,
        body,
    } = instruction
    else {
        return None;
    };
    Some((binding.0, body))
}

fn optional_discard_damage(discard: &Instruction, damage: &Instruction) -> Option<Lowered> {
    use ir::{Count, EventZone, Instruction::Effect, PlayerRef, Recipients, ZoneScope};
    let (chooser, choices) = all_player_phase(discard)?;
    let [
        Effect {
            operation:
                Operation::ChooseObjects {
                    player: PlayerRef::Bound(player),
                    count: Count::UpTo(Expr::Constant(3)),
                    constraints,
                    objects:
                        ObjectSet::Zone {
                            scope:
                                ZoneScope::Players {
                                    zone: EventZone::Hand,
                                    players,
                                },
                            kind: ir::ObjectKind::Card,
                            filter: Filter::Any,
                        },
                },
            result: choice,
        },
        Effect {
            operation:
                Operation::DiscardObjects {
                    objects: ObjectSet::Selected(discarded),
                },
            result: receipt,
        },
    ] = choices.instructions.as_slice()
    else {
        return None;
    };
    if player.0 != chooser
        || !bound_player(players, chooser)
        || !constraints.is_empty()
        || choice.0 != discarded.0
    {
        return None;
    }
    let (recipient, damage) = player_phase(damage)?;
    let (Recipients::Players(players), Expr::Subtract(maximum, discard_count)) =
        super::super::damage::from_source(damage)?
    else {
        return None;
    };
    if !bound_player(players, recipient) || !matches!(maximum.as_ref(), Expr::Constant(3)) {
        return None;
    }
    matches!(discard_count.as_ref(), Expr::CountObjects(objects) if matches!(objects.as_ref(),
        ObjectSet::MovedBy { result, phase: ir::ObjectPhase::After, player: PlayerRef::Bound(player) }
            if result.0 == receipt.0 && player.0 == recipient))
        .then(crate::compiler_discard::optional_discard_then_damage)
}

fn bound_player(players: &ir::PlayerSet, binding: u32) -> bool {
    matches!(players, ir::PlayerSet::One(ir::PlayerRef::Bound(player)) if player.0 == binding)
}

fn minimum_per_player(amount: &Expr) -> Option<&ir::PlayerNumber> {
    let Expr::AmongPlayers {
        players: ir::PlayerSet::All,
        number,
        aggregation: ir::Aggregation::Minimum,
    } = amount
    else {
        return None;
    };
    Some(number)
}

fn equalize_permanents(instruction: &Instruction, kind: PermanentType) -> bool {
    let Some((
        binding,
        Operation::SacrificeAllBut {
            players,
            objects,
            keep,
        },
    )) = player_phase(instruction)
    else {
        return false;
    };
    bound_player(players, binding)
        && objects
            .battlefield_filter()
            .and_then(target_move::type_filter)
            == Some(kind)
        && matches!(minimum_per_player(keep), Some(ir::PlayerNumber::Permanents(filter))
            if target_move::type_filter(filter) == Some(kind))
}

fn equalize_hand(instruction: &Instruction) -> bool {
    let Some((binding, Operation::DiscardAllBut { players, keep })) = player_phase(instruction)
    else {
        return false;
    };
    bound_player(players, binding)
        && matches!(
            minimum_per_player(keep),
            Some(ir::PlayerNumber::CardsInHand)
        )
}

fn fraction(quantity: &Expr) -> Option<(&Expr, u16)> {
    let Expr::Divide {
        numerator,
        denominator,
        rounding: ir::Rounding::Up,
    } = quantity
    else {
        return None;
    };
    let Expr::Constant(divisor @ 2..=4) = denominator.as_ref() else {
        return None;
    };
    Some((numerator, u16::try_from(*divisor).ok()?))
}

fn fractional_life(instruction: &Instruction) -> Option<u16> {
    let (binding, Operation::LoseLife { players, amount }) = player_phase(instruction)? else {
        return None;
    };
    let (numerator, divisor) = fraction(amount)?;
    (bound_player(players, binding)
        && matches!(numerator, Expr::PlayerNumber {
            player: ir::PlayerRef::Bound(player), number: ir::PlayerNumber::Life,
        } if player.0 == binding))
    .then_some(divisor)
}

fn fractional_hand(instruction: &Instruction, divisor: u16) -> bool {
    let Some((
        binding,
        Operation::Discard {
            players,
            amount,
            random: false,
        },
    )) = player_phase(instruction)
    else {
        return false;
    };
    bound_player(players, binding)
        && matches!(fraction(amount), Some((Expr::CountObjects(cards), part)) if part == divisor
            && matches!(cards.as_ref(), ObjectSet::Zone {
                scope: ir::ZoneScope::Players { players, zone: ir::EventZone::Hand },
                kind: ir::ObjectKind::Card, filter: Filter::Any,
            } if bound_player(players, binding)))
}

fn fractional_permanents(instruction: &Instruction, kind: PermanentType, divisor: u16) -> bool {
    let Some((
        binding,
        Operation::Sacrifice {
            players,
            objects,
            choose: Some(ir::Count::AsManyAsCan(amount)),
        },
    )) = player_phase(instruction)
    else {
        return false;
    };
    let Some((Expr::CountObjects(counted), part)) = fraction(amount) else {
        return false;
    };
    let Some(Filter::AllOf(filters)) = counted.battlefield_filter() else {
        return false;
    };
    let ([Filter::CardType(card), Filter::ControlledBy(controller)]
    | [Filter::ControlledBy(controller), Filter::CardType(card)]) = filters.as_slice()
    else {
        return false;
    };
    part == divisor
        && target_move::permanent_type(card) == Some(kind)
        && bound_player(controller, binding)
        && bound_player(players, binding)
        && objects
            .battlefield_filter()
            .and_then(target_move::type_filter)
            == Some(kind)
}
