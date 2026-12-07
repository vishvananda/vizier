//! Stable offer identities for one projected revision and priority grant.

use super::{ActionOffer, MagicEngine, PriorityState, VisibleActionKind};
use vizier_core::{PlayerId, StateRevision};

pub(super) fn priority_grant(engine: &MagicEngine) -> u64 {
    match engine.active_flow().priority {
        PriorityState::Unavailable | PriorityState::TriggerPlacement { .. } => 0,
        PriorityState::Window { revision, .. } => revision.0,
    }
}

pub(super) struct OfferBuilder {
    revision: StateRevision,
    priority_grant: u64,
    pub(super) offers: Vec<ActionOffer>,
}

impl OfferBuilder {
    pub(super) const fn new(revision: StateRevision, priority_grant: u64) -> Self {
        Self {
            revision,
            priority_grant,
            offers: Vec::new(),
        }
    }

    pub(super) fn push(&mut self, kind: VisibleActionKind, source: Option<u64>, label: &str) {
        self.push_selection(kind, label, Vec::new(), Vec::new());
        self.offers.last_mut().expect("inserted offer").source = source;
    }

    pub(super) fn push_selection(
        &mut self,
        kind: VisibleActionKind,
        label: &str,
        object_candidates: Vec<u64>,
        player_candidates: Vec<PlayerId>,
    ) {
        let ordinal = u64::try_from(self.offers.len()).expect("offer count") + 1;
        let id = self
            .revision
            .0
            .checked_mul(1_000_000)
            .and_then(|base| base.checked_add(ordinal))
            .expect("offer identity space");
        self.offers.push(ActionOffer {
            id,
            kind,
            source: None,
            ability_ordinal: None,
            ability_definition: None,
            mana_kind: None,
            triggered_mana_options: Vec::new(),
            effect: None,
            effect_handle: None,
            label: label.to_owned(),
            object_candidates,
            player_candidates,
            banding_candidates: Vec::new(),
            auto_payment_sources: Vec::new(),
            damage_defaults: Vec::new(),
            preview: None,
            priority_grant_id: self.priority_grant,
            expiry_revision: self.revision,
        });
    }

    pub(super) fn finish(self) -> Vec<ActionOffer> {
        self.offers
    }
}
