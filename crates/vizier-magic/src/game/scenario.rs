use vizier_core::PlayerId;

/// Main decks and sideboards supplied when creating a pinned two-player match.
/// Sideboard definitions remain outside the game until a rule brings them in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedMatchDecks {
    pub main: [(PlayerId, Vec<crate::DefinitionId>); 2],
    pub sideboards: [(PlayerId, Vec<crate::DefinitionId>); 2],
}

/// Validated scenario resources and the opening ante policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedMatchScenario {
    pub opening_ante: Option<(PlayerId, u32)>,
    pub opening_hand: usize,
    pub starting_life: [i64; 2],
    pub ante: bool,
    pub opening_permanents: Vec<PinnedOpeningPermanent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PinnedOpeningPermanent {
    pub player: PlayerId,
    pub definition: crate::DefinitionId,
}
