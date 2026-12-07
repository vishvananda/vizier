use vizier_core::{CheckedI64, ObjectId, PlayerId};

use crate::state::{MagicState, ObjectRole, RegionScope, ZoneKind};

use super::CharacteristicError;

pub(super) fn count(
    state: &MagicState,
    source: ObjectId,
    source_player: Option<PlayerId>,
) -> Result<CheckedI64, CharacteristicError> {
    let source_game = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    let source_player = source_player.ok_or(CharacteristicError::UnknownEffectSelector)?;
    let game = state
        .instances
        .get(source_game)
        .ok_or(CharacteristicError::UnknownObject)?;
    let mut count = 0_usize;
    for (_, candidate) in state.objects().iter() {
        if candidate.game != source_game || !matches!(candidate.role, ObjectRole::ZoneCard) {
            continue;
        }
        let region = game
            .regions
            .get(candidate.location.region)
            .ok_or(CharacteristicError::UnknownObject)?;
        if region.kind == ZoneKind::Hand && region.scope == RegionScope::Player(source_player) {
            count = count
                .checked_add(1)
                .ok_or(CharacteristicError::NumericOverflow)?;
        }
    }
    i64::try_from(count)
        .map(CheckedI64::new)
        .map_err(|_| CharacteristicError::NumericOverflow)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::object_characteristic_count;
    use crate::state::{CharacteristicRules, ObjectRole, ZoneKind};
    use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
    use vizier_content_magic::CharacteristicCount;
    use vizier_core::{MatchId, PlayerId};

    pub(crate) fn source_controller_hand_size_counts_only_cards_in_that_player_hand() {
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000f901",
            "name":"Generic Hand Size Source",
            "layout":"normal",
            "type_line":"Creature",
            "oracle_text":"",
            "power":"2",
            "toughness":"2"
        })
        .to_string();
        let filler = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000f902",
            "name":"Generic Hand Size Filler",
            "layout":"normal",
            "type_line":"Basic Land — Forest",
            "oracle_text":""
        })
        .to_string();
        let pack = CardPack::from_json_lines(&format!("{source}\n{filler}")).unwrap();
        let source_definition = pack
            .id_for_oracle("00000000-0000-4000-8000-00000000f901")
            .unwrap();
        let filler_definition = pack
            .id_for_oracle("00000000-0000-4000-8000-00000000f902")
            .unwrap();
        let puzzle = |definition, owner, zone| PuzzleCard {
            definition,
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let engine = MagicEngine::new_puzzle(
            MatchId([91; 16]),
            [1; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards: vec![
                    puzzle(source_definition, PlayerId(1), ZoneKind::Battlefield),
                    puzzle(filler_definition, PlayerId(1), ZoneKind::Hand),
                    puzzle(filler_definition, PlayerId(1), ZoneKind::Hand),
                    puzzle(filler_definition, PlayerId(2), ZoneKind::Hand),
                    puzzle(filler_definition, PlayerId(1), ZoneKind::Graveyard),
                ],
            },
        )
        .unwrap();
        let state = engine.state();
        let subject = state
            .objects()
            .iter()
            .find_map(|(id, object)| {
                (object
                    .representation
                    .card_like()
                    .and_then(crate::state::CardLikeRepresentation::card_definition)
                    == Some(source_definition)
                    && matches!(object.role, ObjectRole::Permanent(_)))
                .then_some(id)
            })
            .unwrap();

        let count = object_characteristic_count(
            state,
            engine.card_pack().catalog(),
            &CharacteristicRules::default(),
            subject,
            CharacteristicCount::SourceControllerHandSize,
        )
        .unwrap();

        assert_eq!(count.get(), 2);
    }
}
