use vizier_content_magic::DefinitionCatalog;
use vizier_core::{ObjectId, PlayerId};

use super::{
    CharacteristicError, CharacteristicRules, MagicState, ObjectRole, Timestamp,
    apply_effects_tracking_control, base_characteristics, static_contribution,
};

impl CharacteristicRules {
    pub fn control_recipient(
        &self,
        operation: crate::state::EffectKindId,
        captures: &[crate::state::TypedValue],
    ) -> Result<Option<PlayerId>, CharacteristicError> {
        match self.effect_operations.get(&operation) {
            Some(super::CharacteristicEffectOperation::SetController {
                controller_capture,
                ..
            }) => super::captured_player(captures, *controller_capture).map(Some),
            Some(_) => Ok(None),
            None => Err(CharacteristicError::UnknownEffectOperation),
        }
    }
}

pub fn player_is_playing(
    state: &MagicState,
    game: crate::state::GameInstanceId,
    player: PlayerId,
) -> bool {
    crate::state::note_read(crate::state::MemoReads::PLAYER_STATE);
    state.instances.get(game).is_some_and(|instance| {
        instance.players.get(&player).is_some_and(|player| {
            matches!(
                player.participation,
                crate::state::PlayerParticipation::Playing
            )
        })
    })
}

pub(super) fn apply_control(
    state: &MagicState,
    object: ObjectId,
    current: &mut crate::state::CurrentCharacteristics,
    recipient: PlayerId,
) -> bool {
    if !state
        .objects()
        .get(object)
        .is_some_and(|object| player_is_playing(state, object.game, recipient))
    {
        return false;
    }
    current.controller = Some(recipient);
    true
}

/// Derives the current controller and when its uninterrupted control began.
///
/// # Errors
///
/// Returns the same typed errors as controller characteristic derivation.
pub fn derive_controller_since(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object_id: ObjectId,
) -> Result<(Option<PlayerId>, Option<Timestamp>), CharacteristicError> {
    super::memo::controller(state, object_id, || {
        derive_controller_since_fresh(state, catalog, rules, object_id)
    })
}

fn derive_controller_since_fresh(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object_id: ObjectId,
) -> Result<(Option<PlayerId>, Option<Timestamp>), CharacteristicError> {
    #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
    crate::state::profile::record_characteristic_controller_derivation();
    let object = state
        .objects()
        .get(object_id)
        .ok_or(CharacteristicError::UnknownObject)?;
    // Nonpermanent roles carry their controller directly. In particular,
    // stack abilities and emblems have no card characteristics to derive.
    let ObjectRole::Permanent(permanent) = &object.role else {
        let controller = super::role_controller(&object.role)
            .or_else(|| crate::state::variant_deck::face_up_controller(state, catalog, object_id));
        return Ok((controller, None));
    };
    let mut controlled_since = Some(permanent.controlled_since);
    let mut current = base_characteristics(object, catalog, rules)?;
    super::defined_choices::apply(state, object_id, catalog, rules, &mut current)?;
    super::bestow::apply(state, object_id, catalog, &mut current);
    super::impending::apply(state, object_id, catalog, &mut current);
    super::reconfigure::apply(state, object_id, catalog, &mut current);
    apply_effects_tracking_control(
        state,
        catalog,
        rules,
        object_id,
        &mut current,
        controlled_since.as_mut(),
    )?;
    static_contribution::apply_controller_since(
        state,
        catalog,
        rules,
        object_id,
        &mut current,
        controlled_since.as_mut(),
    )?;
    Ok((current.controller, controlled_since))
}
