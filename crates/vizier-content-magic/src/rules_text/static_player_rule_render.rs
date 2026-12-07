//! Static player rules have one rendering owner beside permanent restrictions.
use super::{NumberStyle, RulesTextErrorKind, RulesTextToken, TokenBuilder, number};
use crate::{MaximumHandSize, StaticPlayerReference, StaticRestriction};

pub(super) fn render(
    restriction: &StaticRestriction,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let text = match restriction {
        StaticRestriction::MaximumHandSize { player, maximum } => {
            return Ok(render_maximum_hand_size(*player, *maximum));
        }
        StaticRestriction::ControllerHasHexproof => "You have hexproof.",
        StaticRestriction::EffectDiscardMayTopdeck => {
            "If an effect causes you to discard a card, discard it, but you may put it on top of your library instead of into your graveyard."
        }
        StaticRestriction::CantLoseForLifeTotal => {
            "You don't lose the game for having 0 or less life."
        }
        StaticRestriction::PlayersCantGainLife => "Players can't gain life.",
        StaticRestriction::ReplaceLifeGainWithDraw => {
            "If you would gain life, draw that many cards instead."
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "static player rule",
            ));
        }
    };
    Ok(vec![RulesTextToken::Text(text.to_owned())])
}

fn render_maximum_hand_size(
    player: StaticPlayerReference,
    maximum: MaximumHandSize,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    match (player, maximum) {
        (StaticPlayerReference::SourceController, MaximumHandSize::Unlimited) => {
            output.text("You have no maximum hand size.");
        }
        (StaticPlayerReference::ChosenPlayer, MaximumHandSize::Unlimited) => {
            output.text("The chosen player has no maximum hand size.");
        }
        (StaticPlayerReference::SourceController, MaximumHandSize::Fixed(value)) => {
            output.text("Your maximum hand size is ");
            output.token(number(i64::from(value), NumberStyle::Word));
            output.text(".");
        }
        (StaticPlayerReference::ChosenPlayer, MaximumHandSize::Fixed(value)) => {
            output.text("The chosen player's maximum hand size is ");
            output.token(number(i64::from(value), NumberStyle::Word));
            output.text(".");
        }
    }
    output.finish()
}
