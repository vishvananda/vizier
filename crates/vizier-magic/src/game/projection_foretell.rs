use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::{MagicEngine, OfferBuilder, ViewerProjection, VisibleActionKind};
use crate::game::foretell;
use crate::game::mana::spend_mana;
use crate::state::ManaRequirement;

#[cold]
#[inline(never)]
pub(super) fn project_hand_action(
    engine: &MagicEngine,
    viewer: PlayerId,
    object: ObjectId,
    projection: &mut ViewerProjection,
    builder: &mut OfferBuilder,
) {
    let Some(ability) = foretell::ability(engine, object) else {
        return;
    };
    if !foretell::during_own_turn(engine, viewer) {
        return;
    }
    let Some(pool) = engine.player(viewer).map(|player| &player.mana) else {
        return;
    };
    if spend_mana(
        pool,
        &[ManaRequirement::Generic(CheckedI64::new(2))],
        &crate::game::mana::ManaSpendKind::Foretell,
        &engine.mana_spend_permissions(viewer),
        engine.unlimited_mana_for(viewer),
    )
    .is_none()
    {
        return;
    }
    builder.push(
        VisibleActionKind::ActivateAbility,
        Some(projection.handle(object)),
        "Foretell",
    );
    builder
        .offers
        .last_mut()
        .expect("inserted offer")
        .ability_ordinal = Some(ability.ordinal);
}
