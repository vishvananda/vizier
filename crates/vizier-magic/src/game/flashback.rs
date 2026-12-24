//! Flashback permission and provenance for spells cast from the graveyard.

use vizier_content_magic::{AdditionalCostDefinition, CostExprId, FaceDefId, FaceDefinition};

use super::{MagicEngine, ObjectId, PlayerId};
use crate::CardPack;
use crate::state::{CastMethod, ObjectRole, RuleTag, ZoneKind};

/// CR 702.34: this cast method carries the leave-stack exile replacement.
pub(super) const FLASHBACK_CAST: RuleTag = RuleTag(70_234);

pub(super) fn cost_id(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Option<CostExprId> {
    let current = engine.state.active_object(object)?;
    (current.location == engine.location(ZoneKind::Graveyard, Some(player))
        && engine.owner(object) == Some(player))
    .then_some(())?;
    let face = engine.pack.default_face(engine.card_definition(object)?)?;
    let held = super::casting_abilities::held(engine, object);
    super::casting_abilities::flashback(&engine.pack, face, held.as_deref())
}

/// The face whose printed flashback cost a cast of this graveyard card pays.
pub(super) fn face(engine: &MagicEngine, object: ObjectId) -> Option<&FaceDefinition> {
    let cost = cost_id(engine, object, engine.owner(object)?)?;
    engine
        .pack
        .default_face(engine.card_definition(object)?)
        .filter(|face| face.flashback_cost == Some(cost))
}

/// The parts other than mana that a spell's flashback cast paid.
pub(in crate::game) fn paid_parts(
    pack: &CardPack,
    cast_via: CastMethod,
    face: FaceDefId,
) -> &[AdditionalCostDefinition] {
    if cast_via != CastMethod::Alternative(FLASHBACK_CAST) {
        return &[];
    }
    pack.catalog()
        .face(face)
        .map_or(&[], |face| &face.flashback_additional_costs)
}

pub(super) fn can_cast(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    cost_id(engine, object, player).is_some()
}

/// Whether the cast of `object` is a flashback cast: the one that is announced,
/// or the one that its owner can announce from the graveyard.
pub(super) fn casting(engine: &MagicEngine, object: ObjectId) -> bool {
    let spell = engine
        .state
        .active_object(object)
        .and_then(|current| match &current.role {
            ObjectRole::Spell(spell) => Some(spell.cast_via),
            _ => None,
        });
    match spell {
        Some(cast_via) => cast_via == CastMethod::Alternative(FLASHBACK_CAST),
        None => engine
            .owner(object)
            .is_some_and(|owner| can_cast(engine, object, owner)),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeMap;

    use crate::CardPack;
    use crate::state::{Color, ManaRequirement};

    pub(crate) fn assert_printed_flashback_cost_is_distinct_from_normal_spell_cost() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000007234","name":"Generic Flashback Destruction","layout":"normal","mana_cost":"{1}{R}","type_line":"Instant","oracle_text":"Destroy target artifact.\nFlashback {5}{U}{U}","keywords":["Flashback"]}"#;
        let pack = CardPack::from_json_lines(source).expect("flashback pack");
        let card = pack
            .id_for_oracle("00000000-0000-4000-8000-000000007234")
            .expect("card");
        let face = pack.default_face(card).expect("face");
        let flashback = face.flashback_cost.expect("printed flashback cost");
        assert_eq!(
            pack.locked_cost_options(flashback, &BTreeMap::new(), false),
            Some(vec![vec![
                ManaRequirement::Generic(5_i64.into()),
                ManaRequirement::Colored(Color::Blue, 1_i64.into()),
                ManaRequirement::Colored(Color::Blue, 1_i64.into()),
            ]])
        );
        assert_ne!(face.mana_cost, flashback);
    }
}

#[cfg(test)]
#[path = "flashback_checkpoint_tests.rs"]
mod checkpoint_tests;
