use vizier_rules::IntegerDivisionRounding;

use crate::{SubgameDeckSource, SubgameResultPlayers};

#[must_use]
pub const fn subgame_opening_text(decks: SubgameDeckSource) -> &'static str {
    match decks {
        SubgameDeckSource::Libraries => {
            "Players play a Magic subgame, using their libraries as their decks."
        }
    }
}

#[must_use]
pub const fn subgame_result_subject(players: SubgameResultPlayers) -> &'static str {
    match players {
        SubgameResultPlayers::Nonwinners => "Each player who doesn't win the subgame",
        SubgameResultPlayers::Winners => "Each player who wins the subgame",
        SubgameResultPlayers::Participants => "Each player in the subgame",
    }
}

#[must_use]
pub const fn life_fraction_phrase(
    divisor: u16,
    rounding: IntegerDivisionRounding,
) -> Option<&'static str> {
    match (divisor, rounding) {
        (2, IntegerDivisionRounding::Ceiling) => Some("half their life, rounded up"),
        (2, IntegerDivisionRounding::Floor) => Some("half their life, rounded down"),
        (3, IntegerDivisionRounding::Ceiling) => Some("a third of their life, rounded up"),
        (3, IntegerDivisionRounding::Floor) => Some("a third of their life, rounded down"),
        _ => None,
    }
}
