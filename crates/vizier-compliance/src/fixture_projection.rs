//! Fixture control needs rule facts and offers, rather than payment suggestions.
use vizier_core::PlayerId;
use vizier_magic::{MagicEngine, MagicView, ViewerProjection};

pub(crate) fn rules_view(engine: &MagicEngine, viewer: PlayerId) -> MagicView {
    engine.project_with(&mut ViewerProjection::for_player_view(viewer, 1))
}
