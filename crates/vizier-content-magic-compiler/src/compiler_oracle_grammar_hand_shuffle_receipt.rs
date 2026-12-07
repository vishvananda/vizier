//! Match hand shuffles and draws linked by the actual movement receipt.

use oracle_ir_grammar::model::ir::{
    self, EventZone, Expr, Instruction, LibraryPosition, MovementDestination, MovementOrder,
    ObjectFilter, ObjectKind, ObjectPhase, ObjectSet, Operation, PlayerRef, PlayerSet,
};

use crate::{AbilityZone, EffectSpec, HandResetDraw, HandResetMovement, HandShufflePlayers};

use super::{Lowered, is_source_entry, zone_triggers::is_source_death};

pub(super) fn spell(body: &ir::Program) -> Option<Lowered> {
    all_players(body)?;
    Some(crate::compiler_hand_reset::shuffle_hands_then_draw())
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    super::unannounced(announcement).then_some(())?;
    all_players(body)?;
    let (activation, additional) = super::activation::fixed_cost(cost, limits)?;
    Some((
        crate::AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::ResetHands {
                players: HandShufflePlayers::All,
                movement: HandResetMovement::ShuffleIntoLibrary {
                    include_graveyard: false,
                },
                draw: HandResetDraw::MovedFromHand,
            }],
            duration: None,
        },
        "activated.each_player_shuffle_hand_then_draw",
        "hand.shuffle_hand_then_draw",
    ))
}

pub(super) fn triggered(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let entry = is_source_entry(event);
    (entry || is_source_death(event)).then_some(())?;
    super::unannounced(announcement).then_some(())?;
    controller(body)?;
    Some(zone_trigger(entry))
}

pub(in crate::compiler) fn entry_and_death(ability: &ir::Ability) -> Option<Vec<Lowered>> {
    controller(super::zone_triggers::source_entry_or_death_body(ability)?)?;
    Some(vec![zone_trigger(true), zone_trigger(false)])
}

fn zone_trigger(entry: bool) -> Lowered {
    let (from, to) = if entry {
        (None, AbilityZone::Battlefield)
    } else {
        (Some(AbilityZone::Battlefield), AbilityZone::Graveyard)
    };
    (
        crate::compiler_triggers::source_zone_change_effect_ast(
            from,
            Some(to),
            EffectSpec::ResetHands {
                players: HandShufflePlayers::AbilityController,
                movement: HandResetMovement::ShuffleIntoLibrary {
                    include_graveyard: false,
                },
                draw: HandResetDraw::MovedFromHand,
            },
        ),
        "trigger.source_zone_change_shuffle_hand_then_draw",
        "hand.shuffle_hand_then_draw",
    )
}

fn controller(body: &ir::Program) -> Option<()> {
    let [movement, draw] = body.instructions.as_slice() else {
        return None;
    };
    let (PlayerRef::AbilityController, result) = shuffle_move(movement)? else {
        return None;
    };
    let (PlayerRef::AbilityController, receipt) = count_draw(draw)? else {
        return None;
    };
    matches!(receipt, ObjectSet::Transition { phase: ObjectPhase::Before, result: moved } if moved.0 == result.0)
        .then_some(())
}

fn all_players(body: &ir::Program) -> Option<()> {
    let [
        Instruction::ForEachPlayer {
            players: PlayerSet::All,
            binding: moving_player,
            starting_with: None,
            in_chosen_direction: false,
            body: movement,
        },
        Instruction::ForEachPlayer {
            players: PlayerSet::All,
            binding: drawing_player,
            starting_with: None,
            in_chosen_direction: false,
            body: draw,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [movement] = movement.instructions.as_slice() else {
        return None;
    };
    let [draw] = draw.instructions.as_slice() else {
        return None;
    };
    let (PlayerRef::Bound(hand_player), result) = shuffle_move(movement)? else {
        return None;
    };
    let (PlayerRef::Bound(draw_player), receipt) = count_draw(draw)? else {
        return None;
    };
    let ObjectSet::MovedBy {
        result: moved,
        phase: ObjectPhase::Before,
        player: PlayerRef::Bound(receipt_player),
    } = receipt
    else {
        return None;
    };
    (hand_player.0 == moving_player.0
        && moved.0 == result.0
        && draw_player.0 == drawing_player.0
        && receipt_player.0 == drawing_player.0)
        .then_some(())
}

fn shuffle_move(instruction: &Instruction) -> Option<(&PlayerRef, &ir::ResultId)> {
    let Instruction::Effect {
        operation:
            Operation::Move {
                objects:
                    ObjectSet::Zone {
                        kind: ObjectKind::Card,
                        scope:
                            ir::ZoneScope::Players {
                                players: PlayerSet::One(player),
                                zone: EventZone::Hand,
                            },
                        filter: ObjectFilter::Any,
                    },
                destination:
                    MovementDestination::Library {
                        position: LibraryPosition::Shuffled,
                        order: MovementOrder::DestinationDefault,
                        arrival,
                    },
                qualifiers,
            },
        result,
    } = instruction
    else {
        return None;
    };
    (arrival.counters.is_empty() && arrival.states.is_empty() && qualifiers.is_empty())
        .then_some((player, result))
}

fn count_draw(instruction: &Instruction) -> Option<(&PlayerRef, &ObjectSet)> {
    let Instruction::Effect {
        operation:
            Operation::Draw {
                players: PlayerSet::One(player),
                amount: Expr::CountObjects(receipt),
            },
        ..
    } = instruction
    else {
        return None;
    };
    Some((player, receipt))
}

/// Recognize an ordered, nonrandom discard of the controller's entire hand,
/// followed by that controller drawing the number actually discarded plus a
/// fixed nonnegative amount. Classification alone does not admit a program.
pub(in crate::compiler::oracle_grammar) fn controller_discard_hand_then_draw_offset(
    body: &ir::Program,
) -> Option<u32> {
    let [
        Instruction::Effect {
            operation:
                Operation::Discard {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: Expr::CountObjects(hand),
                    random: false,
                },
            result,
        },
        Instruction::Effect {
            operation:
                Operation::Draw {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: Expr::Add(left, right),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(
        hand.as_ref(),
        ObjectSet::Zone {
            kind: ObjectKind::Card,
            scope: ir::ZoneScope::Players {
                players: PlayerSet::One(PlayerRef::AbilityController),
                zone: EventZone::Hand,
            },
            filter: ObjectFilter::Any,
        }
    ) || result.0 == u32::MAX
    {
        return None;
    }
    let (receipt, offset) = match (left.as_ref(), right.as_ref()) {
        (Expr::CountObjects(receipt), Expr::Constant(offset))
        | (Expr::Constant(offset), Expr::CountObjects(receipt)) => (receipt, *offset),
        _ => return None,
    };
    if !matches!(receipt.as_ref(), ObjectSet::Transition {
        phase: ObjectPhase::Before,
        result: moved,
    } if moved.0 == result.0)
    {
        return None;
    }
    u32::try_from(offset)
        .ok()
        .filter(|value| *value <= u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
}

#[cfg(test)]
mod discard_draw_offset_tests {
    use super::*;

    fn body(value: serde_json::Value) -> ir::Program {
        let ability: ir::Ability = serde_json::from_value(value).unwrap();
        let ir::Ability::Activated { body, .. } = ability else {
            panic!("pinned activated ability");
        };
        body
    }

    #[test]
    fn printed_flamecaller_zero_uses_the_discard_receipt_plus_one() {
        let face: serde_json::Value =
            serde_json::from_str(include_str!("testdata/flamecaller-v240-face.json")).unwrap();
        assert_eq!(face["schema_version"], 240);
        let exact = face["readings"][0]["card"]["abilities"][1].clone();
        assert_eq!(
            controller_discard_hand_then_draw_offset(&body(exact.clone())),
            Some(1)
        );
        let mut wrong = exact.clone();
        wrong["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["random"] =
            true.into();
        assert_eq!(controller_discard_hand_then_draw_offset(&body(wrong)), None);
        let mut wrong = exact.clone();
        wrong["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["amount"]["args"]["args"]
            ["scope"]["Players"]["zone"] = "Graveyard".into();
        assert_eq!(controller_discard_hand_then_draw_offset(&body(wrong)), None);
        let mut wrong = exact.clone();
        wrong["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["players"] =
            serde_json::json!({"kind":"All"});
        assert_eq!(controller_discard_hand_then_draw_offset(&body(wrong)), None);
        let mut wrong = exact.clone();
        wrong["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["amount"]["args"]["args"]
            ["filter"] = serde_json::json!({"kind":"CardType", "args":"Creature"});
        assert_eq!(controller_discard_hand_then_draw_offset(&body(wrong)), None);
        let mut wrong = exact.clone();
        wrong["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["players"] =
            serde_json::json!({"kind":"All"});
        assert_eq!(controller_discard_hand_then_draw_offset(&body(wrong)), None);
        let mut wrong = exact.clone();
        wrong["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["amount"]["args"]
            [0]["args"]["args"]["phase"] = "After".into();
        assert_eq!(controller_discard_hand_then_draw_offset(&body(wrong)), None);
        let mut wrong = exact.clone();
        wrong["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["amount"]["args"]
            [0]["args"]["args"]["result"] = 1.into();
        assert_eq!(controller_discard_hand_then_draw_offset(&body(wrong)), None);
        for amount in [-1_i64, i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) + 1] {
            let mut wrong = exact.clone();
            wrong["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["amount"]["args"]
                [1]["args"] = amount.into();
            assert_eq!(controller_discard_hand_then_draw_offset(&body(wrong)), None);
        }
        let mut other_offset = exact;
        other_offset["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["amount"]["args"]
            [1]["args"] = 2.into();
        assert_eq!(
            controller_discard_hand_then_draw_offset(&body(other_offset)),
            Some(2)
        );
    }
}
