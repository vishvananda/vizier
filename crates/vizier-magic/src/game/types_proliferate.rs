use std::collections::BTreeSet;

use vizier_core::{DecisionId, ObjectId, PlayerId, StateRevision};

use super::MagicCommand;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingProliferateDecision {
    pub id: DecisionId,
    pub player: PlayerId,
    pub authority: PlayerId,
    pub expected_revision: StateRevision,
    pub candidates: Vec<ObjectId>,
    pub players: Vec<PlayerId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleProliferateDecision {
    pub id: DecisionId,
    pub revision: StateRevision,
    pub subject: PlayerId,
    pub authority: PlayerId,
    pub objects: Vec<u64>,
    pub players: Vec<PlayerId>,
}

impl PendingProliferateDecision {
    /// Chooses any subset of the offered permanents and players once.
    #[must_use]
    pub fn choose(&self, objects: Vec<ObjectId>, players: Vec<PlayerId>) -> Option<MagicCommand> {
        (objects.iter().copied().collect::<BTreeSet<_>>().len() == objects.len()
            && players.iter().copied().collect::<BTreeSet<_>>().len() == players.len()
            && objects
                .iter()
                .all(|object| self.candidates.contains(object))
            && players.iter().all(|player| self.players.contains(player)))
        .then_some(MagicCommand::ChooseProliferate {
            decision_id: self.id,
            decision_revision: self.expected_revision,
            objects,
            players,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn mixed_selection_accepts_empty_and_distinct_subsets_only() {
        let first = ObjectId::from_parts(1, 1);
        let second = ObjectId::from_parts(2, 1);
        let pending = PendingProliferateDecision {
            id: DecisionId(7),
            player: PlayerId(1),
            authority: PlayerId(1),
            expected_revision: StateRevision(9),
            candidates: vec![first],
            players: vec![PlayerId(1), PlayerId(2)],
        };
        assert!(pending.choose(vec![], vec![]).is_some());
        assert!(matches!(pending.choose(vec![first], vec![PlayerId(2)]),
            Some(MagicCommand::ChooseProliferate { objects, players, .. })
                if objects == vec![first] && players == vec![PlayerId(2)]));
        assert!(pending.choose(vec![first, first], vec![]).is_none());
        assert!(pending.choose(vec![second], vec![]).is_none());
        assert!(
            pending
                .choose(vec![], vec![PlayerId(2), PlayerId(2)])
                .is_none()
        );
        assert!(pending.choose(vec![], vec![PlayerId(3)]).is_none());
    }
}
