//! Entry triggers that move a counted number of cards: opponents discard, or the controller mills.
use super::super::fragments::TokenBuilder;
use super::super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use super::SimpleTriggerContext;

pub(super) fn group_discard(output: &mut TokenBuilder, group: crate::DiscardGroup, count: i64) {
    output.text(match group {
        crate::DiscardGroup::Opponents => "each opponent discards ",
        crate::DiscardGroup::All => "each player discards ",
    });
    if count == 1 {
        output.text("a card.");
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression: crate::NumberExpr::Constant(count),
            style: NumberStyle::Word,
        }));
        output.text(" cards.");
    }
}

pub(super) fn mill(
    output: &mut TokenBuilder,
    context: SimpleTriggerContext,
    count: u16,
    recovery: bool,
) -> Result<(), RulesTextErrorKind> {
    if context != SimpleTriggerContext::SourceEnters
        && (recovery
            || !matches!(
                context,
                SimpleTriggerContext::ControllerUpkeep
                    | SimpleTriggerContext::SourceLeaves
                    | SimpleTriggerContext::SourceDies
                    | SimpleTriggerContext::SourceAttacks
            ))
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller mill trigger context",
        ));
    }
    output.text(", mill ");
    super::super::zone_render::append_card_count(output, i64::from(count));
    output.text(".");
    if recovery {
        output.text(" You may put a land card from your graveyard on top of your library.");
    }
    Ok(())
}
