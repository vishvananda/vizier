//! Upkeep payments that stop at the first player who chooses either branch.

use oracle_ir_grammar::model::ir;

use super::super::{Lowered, payment, single_operation};
use ir::{Expr::Constant, ObjectRef::Source, ObjectSet, Operation, PlayerRef, PlayerSet};

pub(super) fn lower(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    if !matches!(
        event,
        ir::EventSpec::Turn {
            point: ir::TurnPoint::UpkeepBegins,
            players: PlayerSet::All,
        }
    ) {
        return None;
    }
    let (payer, cost, crate::ResolutionPaymentOutcome::Paid, then) =
        payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    if !first_willing(payer)
        || !matches!(
            single_operation(then)?,
            Operation::Destroy {
                objects: ObjectSet::One(Source),
                regeneration: true,
            }
        )
    {
        return None;
    }
    let [ir::CostPart::Choice(options)] = cost.parts.as_slice() else {
        return None;
    };
    let [sacrifice, take_damage] = options.as_slice() else {
        return None;
    };
    let (count, objects) = payment::selected_sacrifice(sacrifice)?;
    if payment::battlefield_type(objects)? != crate::PermanentType::Land {
        return None;
    }
    let [ir::CostPart::PlayerAction { player, body }] = take_damage.parts.as_slice() else {
        return None;
    };
    let Operation::DealDamage {
        source: Source,
        amount: Constant(damage),
        recipients: ir::Recipients::Players(PlayerSet::One(recipient)),
        preventable: true,
        rider: None,
        additional: additional_damage,
    } = single_operation(body)?
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    (first_willing(player) && first_willing(recipient) && *damage > 0)
        .then(|| crate::compiler_triggers::any_player_sacrifice_or_damage(count, *damage))
}

fn first_willing(player: &PlayerRef) -> bool {
    matches!(player, PlayerRef::FirstWilling(players) if matches!(players.as_ref(), PlayerSet::All))
}
