/// A resolution stage that suspends its game before running the ability's
/// resolution program. That program receives the selected result players as
/// a single `PlayerSet` parameter after the enclosing game resumes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolutionSubgameDefinition {
    pub decks: SubgameDeckSource,
    pub result_players: SubgameResultPlayers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubgameDeckSource {
    Libraries,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubgameResultPlayers {
    Nonwinners,
    Winners,
    Participants,
}
