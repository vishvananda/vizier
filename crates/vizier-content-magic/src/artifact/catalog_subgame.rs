use super::{ArtifactError, Decoder, Encoder, unknown};
use crate::{ResolutionSubgameDefinition, SubgameDeckSource, SubgameResultPlayers};

pub(super) fn encode(
    encoder: &mut Encoder,
    subgame: Option<&ResolutionSubgameDefinition>,
) -> Result<(), ArtifactError> {
    encoder.option(subgame, |encoder, subgame| {
        encoder.u8(match subgame.decks {
            SubgameDeckSource::Libraries => 1,
        });
        encoder.u8(match subgame.result_players {
            SubgameResultPlayers::Nonwinners => 1,
            SubgameResultPlayers::Winners => 2,
            SubgameResultPlayers::Participants => 3,
        });
        Ok(())
    })
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
) -> Result<Option<ResolutionSubgameDefinition>, ArtifactError> {
    decoder.option(|decoder| {
        let decks = match decoder.u8()? {
            1 => SubgameDeckSource::Libraries,
            tag => return Err(unknown("subgame_decks", tag)),
        };
        let result_players = match decoder.u8()? {
            1 => SubgameResultPlayers::Nonwinners,
            2 => SubgameResultPlayers::Winners,
            3 => SubgameResultPlayers::Participants,
            tag => return Err(unknown("subgame_result_players", tag)),
        };
        Ok(ResolutionSubgameDefinition {
            decks,
            result_players,
        })
    })
}
