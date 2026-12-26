//! "Reveal any number of artifact cards in your hand. Add {C}{C} for each
//! card revealed this way." A mana ability resolves at once after its
//! activation (rule 605.3b), so no player can act between the choice of the
//! cards and the mana. The player therefore names the cards as they activate
//! the ability, as the X of a reveal of X cards, and every result of the game
//! is the same. The choice is no cost of the printed ability: zero cards is
//! always allowed, and an effect that changes costs does not see it.
//!
//! Work: one test of the printed instructions.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

/// The same ability with the choice made as it is activated. `None` is
/// another ability: nothing else can stand between the choice and the mana.
pub(super) fn announced(ability: &ir::Ability) -> Option<ir::Ability> {
    let ir::Ability::Activated {
        origin,
        cost,
        limits,
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    // An ability with a target or a loyalty cost is no mana ability (rule
    // 605.1a).
    if !announcement.targets.is_empty()
        || announcement.modes.is_some()
        || cost
            .parts
            .iter()
            .any(|part| matches!(part, ir::CostPart::Loyalty(..)))
    {
        return None;
    }
    let [choose, reveal, add] = body.instructions.as_slice() else {
        return None;
    };
    let ir::Instruction::Effect {
        result: chosen,
        operation:
            ir::Operation::ChooseObjects {
                player: ir::PlayerRef::AbilityController,
                objects:
                    ir::ObjectSet::Zone {
                        scope:
                            ir::ZoneScope::Players {
                                zone: ir::EventZone::Hand,
                                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                            },
                        kind: ir::ObjectKind::Card,
                        filter,
                    },
                count: ir::Count::AnyNumber,
                constraints,
            },
    } = choose
    else {
        return None;
    };
    let ir::Instruction::Effect {
        operation: ir::Operation::Reveal { objects },
        ..
    } = reveal
    else {
        return None;
    };
    let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::AddMana {
                players,
                mana:
                    ir::ManaProduction::Repeat {
                        amount: ir::Expr::CountObjects(counted),
                        production,
                        choice,
                    },
                restriction,
            },
    } = add
    else {
        return None;
    };
    let selected =
        |set: &ir::ObjectSet| matches!(set, ir::ObjectSet::Selected(id) if id.0 == chosen.0);
    if !constraints.is_empty() || !selected(objects) || !selected(counted) {
        return None;
    }
    let mut cost = cost.clone();
    cost.parts.push(ir::CostPart::Reveal {
        count: ir::Count::Exactly(ir::Expr::AnnouncedX),
        filter: filter.clone(),
        random: false,
    });
    let mut body = body.clone();
    body.instructions = vec![ir::Instruction::Effect {
        result: result.clone(),
        operation: ir::Operation::AddMana {
            players: players.clone(),
            mana: ir::ManaProduction::Repeat {
                amount: ir::Expr::AnnouncedX,
                production: production.clone(),
                choice: choice.clone(),
            },
            restriction: restriction.clone(),
        },
    }];
    Some(ir::Ability::Activated {
        origin: origin.clone(),
        cost,
        limits: limits.clone(),
        announcement: announcement.clone(),
        body,
    })
}
