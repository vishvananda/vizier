//! Life guards follow the current derived controller, independent of ownership.
use super::super::{
    CharacteristicError, CharacteristicRules, permanent_set::derive_before_abilities,
};
use crate::state::MagicState;
use vizier_content_magic::DefinitionCatalog;
use vizier_core::ObjectId;

pub(super) fn controller_life_at_most(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    threshold: i64,
) -> Result<bool, CharacteristicError> {
    crate::state::note_board_read();
    let object = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?;
    let controller = derive_before_abilities(state, catalog, rules, source)?.controller;
    let game = state
        .instances
        .get(object.game)
        .ok_or(CharacteristicError::UnknownObject)?;
    Ok(controller
        .and_then(|player| game.players.get(&player))
        .is_some_and(|player| player.life.get() <= threshold))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::state::{ObjectRole, ZoneKind};
    use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
    use vizier_core::{MatchId, PlayerId};

    pub(crate) fn life_guard_tracks_current_controller_and_inclusive_threshold() {
        let card = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009802", "name":"Generic Life Guard", "layout":"normal", "type_line":"Creature", "power":"2", "toughness":"3", "oracle_text":"Fateful hour — As long as you have 5 or less life, other creatures you control get +1/+4.", "keywords":["Fateful hour"]});
        let pack = CardPack::from_json_lines(&card.to_string()).unwrap();
        let definition = pack
            .id_for_oracle("00000000-0000-4000-8000-000000009802")
            .unwrap();
        let engine = MagicEngine::new_puzzle(
            MatchId([86; 16]),
            [1; 32],
            pack,
            &PuzzleSetup {
                life: [5, 6],
                cards: vec![PuzzleCard {
                    definition,
                    owner: PlayerId(1),
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                }],
            },
        )
        .unwrap();
        let mut state = engine.state().clone();
        let source = state
            .objects()
            .iter()
            .find_map(|(id, obj)| matches!(obj.role, ObjectRole::Permanent(_)).then_some(id))
            .unwrap();
        let catalog = engine.card_pack().catalog();
        let rules = CharacteristicRules::default();
        assert!(controller_life_at_most(&state, catalog, &rules, source, 5).unwrap());
        let ObjectRole::Permanent(permanent) =
            &mut state.objects_mut().get_mut(source).unwrap().role
        else {
            panic!("permanent")
        };
        permanent.base_controller = PlayerId(2);
        assert!(!controller_life_at_most(&state, catalog, &rules, source, 5).unwrap());
        for life in [4, 5, 6] {
            state
                .instances
                .get_mut(state.root_game)
                .unwrap()
                .players
                .get_mut(&PlayerId(2))
                .unwrap()
                .life = life.into();
            assert_eq!(
                controller_life_at_most(&state, catalog, &rules, source, 5).unwrap(),
                life <= 5
            );
        }
    }
}
