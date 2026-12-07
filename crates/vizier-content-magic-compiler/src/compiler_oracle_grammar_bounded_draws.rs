//! Match quantity choices and the optional life rider's actual-draw result.
use oracle_ir::ir::{
    self, Expr, Instruction, ObjectPhase, ObjectSet, Operation, PlayerRef, PlayerSet,
};
use vizier_content_magic::bounded_player_draws::Terms;

pub(super) fn spell(announcement: &ir::Announcement, body: &ir::Program) -> Option<super::Lowered> {
    super::unannounced(announcement).then_some(())?;
    let [choices, rider] = body.instructions.as_slice() else {
        return None;
    };
    let (mut terms, result) = draw(choices)?;
    terms.life_per_undrawn_card = life(rider, terms.maximum, result)?;
    (!terms.other_players_only).then(|| crate::compiler_bounded_player_draws::ability(terms, false))
}

pub(super) fn entry(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<super::Lowered> {
    if !super::is_source_entry(event) || !super::unannounced(announcement) {
        return None;
    }
    let [choices] = body.instructions.as_slice() else {
        return None;
    };
    let (terms, _) = draw(choices)?;
    Some(crate::compiler_bounded_player_draws::ability(terms, true))
}

fn draw(choices: &Instruction) -> Option<(Terms, u32)> {
    let Instruction::ForEachPlayer {
        players,
        binding,
        body,
        starting_with: None,
        in_chosen_direction: false,
    } = choices
    else {
        return None;
    };
    let [
        Instruction::Effect {
            operation:
                Operation::DrawUpTo {
                    players: PlayerSet::One(PlayerRef::Bound(recipient)),
                    amount: Expr::Constant(maximum),
                },
            result,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let other_players_only = match players {
        PlayerSet::All => false,
        PlayerSet::OthersThan(PlayerRef::AbilityController) => true,
        _ => return None,
    };
    let terms = Terms {
        maximum: u16::try_from(*maximum).ok()?,
        other_players_only,
        life_per_undrawn_card: 0,
    };
    (terms.valid() && recipient.0 == binding.0).then_some((terms, result.0))
}

fn life(rider: &Instruction, maximum: u16, draw: u32) -> Option<u16> {
    let Instruction::Effect {
        operation:
            Operation::GainLife {
                players: PlayerSet::All,
                amount: Expr::Multiply(gain, shortfall),
            },
        ..
    } = rider
    else {
        return None;
    };
    let (Expr::Constant(gain), Expr::Subtract(total, observed)) =
        (gain.as_ref(), shortfall.as_ref())
    else {
        return None;
    };
    let Expr::CountObjects(objects) = observed.as_ref() else {
        return None;
    };
    let ObjectSet::MovedBy {
        phase: ObjectPhase::After,
        player: PlayerRef::Acting,
        result,
    } = objects.as_ref()
    else {
        return None;
    };
    let gain = u16::try_from(*gain).ok()?;
    (gain > 0
        && matches!(total.as_ref(), Expr::Constant(value) if *value == i64::from(maximum))
        && result.0 == draw)
        .then_some(gain)
}
