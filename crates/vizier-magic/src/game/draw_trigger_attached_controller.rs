use vizier_content_magic::TriggerControllerScope;
use vizier_core::PlayerId;

pub(super) fn matches(
    scope: TriggerControllerScope,
    attached_player: Option<PlayerId>,
    drawing_player: Option<PlayerId>,
) -> bool {
    match scope {
        TriggerControllerScope::AttachedController => {
            attached_player.is_some() && attached_player == drawing_player
        }
        TriggerControllerScope::Any
        | TriggerControllerScope::SourceController
        | TriggerControllerScope::OpponentOfSourceController
        | TriggerControllerScope::ChosenPlayer => true,
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::game) fn attached_scope_matches_draws_by_the_attached_player() {
        let enchanted = PlayerId(2);
        assert!(matches(
            TriggerControllerScope::AttachedController,
            Some(enchanted),
            Some(enchanted),
        ));
        assert!(!matches(
            TriggerControllerScope::AttachedController,
            Some(enchanted),
            Some(PlayerId(3)),
        ));
        assert!(!matches(
            TriggerControllerScope::AttachedController,
            None,
            Some(enchanted),
        ));
    }
}
