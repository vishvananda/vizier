//! The rules history in the public view: what a viewer knows of the game's
//! past that its rules read.

use vizier_content_magic::CardDefId;
use vizier_core::PlayerId;

use super::{MagicEngine, ViewerProjection};

/// A fact of the rules history as a viewer knows it; its turn is the turn's
/// id, as [`VisibleTurn::id`].
pub type VisibleHistoryFact = crate::state::HistoryFact<VisibleHistoryObject, u64, ()>;

/// An object a fact of the rules history names, as a viewer knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleHistoryObject {
    /// The viewer's handle for it, while it is where the viewer sees it.
    pub handle: Option<u64>,
    /// Its card, when it has left and its snapshot shows one.
    pub card: Option<CardDefId>,
}

impl MagicEngine {
    /// The rules history of the active flow as `viewer` knows it: an object
    /// the viewer was not shown is not named, a snapshot is named by its
    /// card, and which card an opponent drew is theirs to know.
    #[cold]
    #[inline(never)]
    pub(super) fn project_history(
        &self,
        viewer: PlayerId,
        projection: &ViewerProjection,
    ) -> Vec<VisibleHistoryFact> {
        use crate::state::{HistoryFactKind, HistorySpan, ObjectReference};
        let flow = self.active_flow_id();
        let turn = self.active_flow().turn.turn;
        self.active_game()
            .rules_history
            .facts
            .iter()
            .filter(|fact| {
                fact.flow == flow && (fact.span == HistorySpan::Game || fact.turn == turn)
            })
            .filter_map(|fact| {
                let mut known = fact.map_known(
                    |reference| match reference {
                        ObjectReference::Live(object) => Some(VisibleHistoryObject {
                            handle: Some(projection.issued_handle(*object)?),
                            card: None,
                        }),
                        ObjectReference::LastKnown(snapshot) => {
                            let retained = self.recipient_retained_state(viewer, *snapshot)?;
                            Some(VisibleHistoryObject {
                                handle: None,
                                card: self.retained_definition(viewer, retained),
                            })
                        }
                    },
                    |turn| Some(turn.0),
                    |_| Some(()),
                )?;
                if let HistoryFactKind::Drew { player, card, .. } = &mut known.kind
                    && *player != viewer
                {
                    *card = None;
                }
                Some(known)
            })
            .collect()
    }
}
