//! Static player rules have one rendering owner beside permanent restrictions.
use super::{NumberStyle, RulesTextErrorKind, RulesTextToken, TokenBuilder, number};
use crate::{MaximumHandSize, StaticPlayerReference, StaticRestriction};
use vizier_rules::ProhibitedPlayers;

pub(super) fn render(
    restriction: &StaticRestriction,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let text = match restriction {
        StaticRestriction::MaximumHandSize { player, maximum } => {
            return Ok(render_maximum_hand_size(*player, *maximum));
        }
        StaticRestriction::ControllerDamageKeepsLife => "Damage doesn't cause you to lose life.",
        StaticRestriction::OpponentsHandsRevealed => {
            "Your opponents play with their hands revealed."
        }
        StaticRestriction::PlayersTopCardsRevealed => {
            "Players play with the top card of their libraries revealed."
        }
        StaticRestriction::ControllerGainsLifeFromRadiation => {
            "You gain life rather than lose life from radiation."
        }
        StaticRestriction::ControllerHasHexproof => "You have hexproof.",
        StaticRestriction::PlayersHaveHexproof => "Players have hexproof.",
        StaticRestriction::PlayersHandsRevealed => "Players play with their hands revealed.",
        StaticRestriction::ControllerIgnoresOpponentsCreatureHexproof => {
            "You can target creatures of opponents as though they didn't have hexproof."
        }
        StaticRestriction::ControllerIgnoresOpponentsHexproof => {
            "You can target opponents as though they didn't have hexproof."
        }
        StaticRestriction::TapOthersForMana {
            permanent,
            payments: crate::ManaPayments::CAST,
        } => {
            return Ok(vec![RulesTextToken::Text(format!(
                "You may tap {}s you don't control for mana. Spend this mana only to cast spells.",
                permanent.oracle_name().to_ascii_lowercase()
            ))]);
        }
        StaticRestriction::ControllerHasShroud => "You have shroud.",
        StaticRestriction::ControllerHasProtection(quality) => protection(quality),
        StaticRestriction::GraveyardCardsCantBeTargeted => {
            "Cards in graveyards can't be the targets of spells or abilities."
        }
        StaticRestriction::ControllerDevotionBonus { amount } => {
            let mut output = TokenBuilder::default();
            output.text(
                "Your devotion to each color and each combination of colors is increased by ",
            );
            output.token(number(i64::from(*amount), NumberStyle::Word));
            output.text(".");
            return Ok(output.finish());
        }
        StaticRestriction::AdditionalVote { optional: false } => {
            "While voting, you get an additional vote."
        }
        StaticRestriction::AdditionalVote { optional: true } => {
            "While voting, you may vote an additional time."
        }
        StaticRestriction::KeepsUnspentMana { players, types } => {
            return Ok(vec![RulesTextToken::Text(render_kept_mana(
                *players, *types,
            ))]);
        }
        StaticRestriction::UnspentManaBecomes { mana_type, .. } => {
            return Ok(vec![RulesTextToken::Text(format!(
                "If you would lose unspent mana, that mana becomes {} instead.",
                mana_type_name(*mana_type)
            ))]);
        }
        StaticRestriction::EffectDiscardMayTopdeck => {
            "If an effect causes you to discard a card, discard it, but you may put it on top of your library instead of into your graveyard."
        }
        StaticRestriction::ControllerPlaneswalkersKeepZeroLoyalty => {
            "Planeswalkers you control with zero loyalty aren't put into your graveyard."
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

fn protection(quality: &crate::PlayerProtectionQuality) -> &'static str {
    match quality {
        crate::PlayerProtectionQuality::Opponents => {
            "You have protection from each of your opponents."
        }
        crate::PlayerProtectionQuality::Objects { .. } => "You have protection from a quality.",
    }
}

fn mana_type_name(mana_type: u8) -> &'static str {
    ["white", "blue", "black", "red", "green", "colorless"]
        .get(usize::from(mana_type))
        .copied()
        .unwrap_or("colorless")
}

fn render_kept_mana(players: ProhibitedPlayers, types: u8) -> String {
    let named = (0..6)
        .filter(|mana_type| types & (1 << mana_type) != 0)
        .map(mana_type_name)
        .collect::<Vec<_>>();
    let mana = if named.len() == 6 {
        "unspent mana".to_owned()
    } else {
        format!("unspent {} mana", named.join(" and "))
    };
    let subject = if players == ProhibitedPlayers::EachPlayer {
        "Players don't"
    } else {
        "You don't"
    };
    format!("{subject} lose {mana} as steps and phases end.")
}

fn render_maximum_hand_size(
    player: StaticPlayerReference,
    maximum: MaximumHandSize,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    if maximum == MaximumHandSize::Unlimited {
        output.text(match player {
            StaticPlayerReference::SourceController => "You have no maximum hand size.",
            StaticPlayerReference::ChosenPlayer => "The chosen player has no maximum hand size.",
            StaticPlayerReference::Opponents => "Your opponents have no maximum hand size.",
            StaticPlayerReference::EachPlayer => "Players have no maximum hand size.",
        });
        return output.finish();
    }
    output.text(match player {
        StaticPlayerReference::SourceController => "Your maximum hand size is ",
        StaticPlayerReference::ChosenPlayer => "The chosen player's maximum hand size is ",
        StaticPlayerReference::Opponents => "Each opponent's maximum hand size is ",
        StaticPlayerReference::EachPlayer => "Each player's maximum hand size is ",
    });
    let amount = match maximum {
        MaximumHandSize::SourceCounters(kind) => {
            output.text("equal to the number of ");
            output.text(kind.source_name());
            output.text(" counters on this permanent.");
            return output.finish();
        }
        MaximumHandSize::LessGraveyardCardTypes(value) => {
            output.text("equal to ");
            output.token(number(i64::from(value), NumberStyle::Word));
            output.text(" minus the number of card types among cards in your graveyard.");
            return output.finish();
        }
        MaximumHandSize::Fixed(value) => i64::from(value),
        MaximumHandSize::Adjust(delta) => {
            output.text(if delta < 0 {
                "reduced by "
            } else {
                "increased by "
            });
            i64::from(delta).abs()
        }
        MaximumHandSize::Unlimited => unreachable!("rendered above"),
    };
    output.token(number(amount, NumberStyle::Word));
    output.text(".");
    output.finish()
}
