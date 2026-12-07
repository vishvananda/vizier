use super::{MagicEngine, ShuffledSetupOptions};
use crate::{CardPack, CompanionSelection, PinnedMatchDecks, PinnedMatchScenario, SetupError};
use vizier_core::{Hash256, MatchId, ValidateDomain};

impl MagicEngine {
    /// Trusted authoring of an initial position with predeclared companions.
    /// Live matches use the shuffled pregame constructor instead. This accepts
    /// only a fresh initialization record, never a resumed match or command.
    ///
    /// # Errors
    /// Refuses a noninitial record or an invalid declaration.
    #[doc(hidden)]
    pub fn from_initial_companion_setup(
        pack: CardPack,
        record: crate::MagicEngineRecord,
        selection: &CompanionSelection,
    ) -> Result<Self, SetupError> {
        if record.state != record.initial_state
            || record.had_committed_batch
            || record.journal_base_state.is_some()
            || record.boundary_work.is_some()
            || !record.batches.is_empty()
            || !record.idempotency.is_empty()
            || record.in_flight.is_some()
        {
            return Err(SetupError::InvalidCompanion);
        }
        let mut engine = Self::from_serialization_record(pack, record)
            .map_err(|_| SetupError::InvalidCompanion)?;
        crate::game::companion::install(&mut engine, selection)?;
        engine.state.validate().map_err(SetupError::State)?;
        engine.initial_state = crate::game::share_state(engine.state.clone());
        Ok(engine)
    }

    /// Validate and reveal companions before any shuffle, ante, or opening deal.
    ///
    /// # Errors
    /// Refuses invalid companion declarations and the ordinary match setup errors.
    pub fn new_shuffled_pinned_companion_scenario(
        match_id: MatchId,
        seed: [u8; 32],
        pack: CardPack,
        decks: PinnedMatchDecks,
        scenario: &PinnedMatchScenario,
        companions: &CompanionSelection,
        format_hash: Hash256,
    ) -> Result<Self, SetupError> {
        Self::new_shuffled_match_with_outside_game(
            match_id,
            seed,
            pack,
            decks.main,
            decks.sideboards,
            ShuffledSetupOptions {
                opening_ante: scenario.opening_ante,
                opening_permanents: &scenario.opening_permanents,
                opening_hand: scenario.opening_hand,
                starting_life: scenario.starting_life,
                unlimited_mana: false,
                ante: scenario.ante,
                format_hash: Some(format_hash),
                companions: Some(companions),
            },
        )
    }
}
