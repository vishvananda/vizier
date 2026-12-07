//! Imported player-view choices must agree with their recipient graph rows.

use crate::{
    CardPack, MagicView, PlayerView, PlayerViewError, RecipientCheckpoint, SimulationError,
};

pub(super) fn assert_changed_decision_rejected(
    pack: &CardPack,
    player: &PlayerView,
    field: &'static str,
    change: impl FnOnce(&mut MagicView),
) {
    let mut view = player.view().clone();
    change(&mut view);
    assert_eq!(
        PlayerView::from_parts(
            pack,
            player.match_id(),
            player.projection_epoch(),
            view,
            player.recipient().clone(),
            (
                player.text_recipes().clone(),
                player.trigger_text_recipes().clone(),
            ),
            player.decision_parent(),
        ),
        Err(PlayerViewError::InconsistentFact(field))
    );
}

pub(super) fn assert_missing_chooser_continuation_rejected(pack: &CardPack, view: &PlayerView) {
    let mut incomplete = view.recipient().graph().clone();
    incomplete.pending_payment = None;
    let incomplete = RecipientCheckpoint::new(
        view.recipient().knowledge().clone(),
        incomplete,
        view.recipient().rights().clone(),
    )
    .expect("checkpoint structure");
    assert_eq!(
        PlayerView::from_parts(
            pack,
            view.match_id(),
            view.projection_epoch(),
            view.view().clone(),
            incomplete,
            (
                view.text_recipes().clone(),
                view.trigger_text_recipes().clone(),
            ),
            view.decision_parent(),
        ),
        Err(PlayerViewError::Graph(SimulationError::IncompleteKnowledge))
    );
}

pub(super) fn assert_reordered_target_options_rejected(pack: &CardPack, player: &PlayerView) {
    assert_changed_decision_rejected(pack, player, "decision.targets.options", |view| {
        let decision = view.decision.as_mut().expect("target choice");
        assert!(decision.groups[0].candidates.len() > 1);
        decision.groups[0].candidates.reverse();
        decision.options = decision
            .groups
            .iter()
            .flat_map(|group| group.candidates.iter().copied())
            .collect();
    });
}
