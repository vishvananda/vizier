//! Hand conditions read "you": the derived controller, or the owner of a card
//! that no player controls.
use super::super::{CharacteristicError, CharacteristicRules};
use crate::state::{MagicState, ObjectRole, RegionScope, ZoneKind};
use vizier_content_magic::DefinitionCatalog;
use vizier_core::ObjectId;

pub(super) fn controller_hand_empty(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
) -> Result<bool, CharacteristicError> {
    Ok(controller_hand_count(state, catalog, rules, source, 1)? == Some(0))
}

pub(super) fn controller_hand_at_least(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    minimum: u32,
) -> Result<bool, CharacteristicError> {
    let minimum = usize::try_from(minimum).unwrap_or(usize::MAX);
    Ok(controller_hand_count(state, catalog, rules, source, minimum)? == Some(minimum))
}

/// Read at most the requested number of cards from the controller's hand.
/// A source without a controller cannot satisfy either hand condition.
fn controller_hand_count(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    limit: usize,
) -> Result<Option<usize>, CharacteristicError> {
    crate::state::note_board_read();
    let object = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?;
    let Some(controller) = super::source_player(state, catalog, rules, source)? else {
        return Ok(None);
    };
    let game = state
        .instances
        .get(object.game)
        .ok_or(CharacteristicError::UnknownObject)?;
    let Some((id, hand)) = game.regions.iter().find(|(_, region)| {
        region.kind == ZoneKind::Hand && region.scope == RegionScope::Player(controller)
    }) else {
        return Ok(None);
    };
    let count = hand
        .loose_objects
        .iter()
        .chain(
            hand.containers
                .iter()
                .flat_map(|(_, container)| container.objects.iter()),
        )
        .filter(|&&candidate| {
            state.objects().get(candidate).is_some_and(|card| {
                card.game == object.game
                    && card.location.region == id
                    && matches!(card.role, ObjectRole::ZoneCard)
            })
        })
        .take(limit)
        .count();
    Ok(Some(count))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
    use vizier_core::{MatchId, PlayerId};

    pub(crate) fn hand_condition_tracks_control_and_current_zone_only() {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000004101","name":"Generic Empty Hand Creature","layout":"normal","type_line":"Creature","power":"2","toughness":"3","oracle_text":"Hellbent — This creature gets +3/+2 as long as you have no cards in hand.","keywords":["Hellbent"]});
        let prop = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000004102","name":"Generic Hand Artifact","layout":"normal","type_line":"Artifact","oracle_text":"{T}: Add {C}."});
        let pack = CardPack::from_json_lines(&format!("{source}\n{prop}")).unwrap();
        let source_def = pack
            .id_for_oracle("00000000-0000-4000-8000-000000004101")
            .unwrap();
        let prop_def = pack
            .id_for_oracle("00000000-0000-4000-8000-000000004102")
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
            MatchId([85; 16]),
            [1; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards: vec![
                    puzzle(source_def, PlayerId(1), ZoneKind::Battlefield),
                    puzzle(prop_def, PlayerId(2), ZoneKind::Hand),
                    puzzle(prop_def, PlayerId(1), ZoneKind::Graveyard),
                ],
            },
        )
        .unwrap();
        let mut state = engine.state().clone();
        let source = state
            .objects()
            .iter()
            .find_map(|(id, object)| matches!(object.role, ObjectRole::Permanent(_)).then_some(id))
            .unwrap();
        let catalog = engine.card_pack().catalog();
        let rules = CharacteristicRules::default();
        assert!(controller_hand_empty(&state, catalog, &rules, source).unwrap());
        let ObjectRole::Permanent(permanent) =
            &mut state.objects_mut().get_mut(source).unwrap().role
        else {
            panic!("permanent")
        };
        permanent.base_controller = PlayerId(2);
        assert!(
            !controller_hand_empty(&state, catalog, &rules, source).unwrap(),
            "control changes the observed hand without changing ownership"
        );
        let game = state.instances.get(state.root_game).unwrap();
        let hand = game
            .regions
            .iter()
            .find_map(|(id, region)| {
                (region.kind == ZoneKind::Hand && region.scope == RegionScope::Player(PlayerId(2)))
                    .then_some(id)
            })
            .unwrap();
        let graveyard = game
            .regions
            .iter()
            .find_map(|(id, region)| {
                (region.kind == ZoneKind::Graveyard
                    && region.scope == RegionScope::Player(PlayerId(2)))
                .then_some(id)
            })
            .unwrap();
        let card = state
            .objects()
            .iter()
            .find_map(|(id, object)| (object.location.region == hand).then_some(id))
            .unwrap();
        state.objects_mut().get_mut(card).unwrap().location.region = graveyard;
        assert!(
            controller_hand_empty(&state, catalog, &rules, source).unwrap(),
            "departing hand disables the near miss"
        );
    }
}
