use prost::Message;
use std::collections::BTreeMap;

use super::{ClientKernel, KernelError, encode_hex};
use crate::render::apply_client_state;

impl ClientKernel {
    pub(super) fn expire_player_view(&mut self) {
        self.player_view_text = None;
        self.recipient_actions = None;
        self.model.player_view_delivery = None;
    }

    pub(super) fn player_view_delivery(&self) -> Result<Option<u64>, KernelError> {
        if self.view_transport == super::ViewTransport::Legacy {
            return Ok(None);
        }
        let delivery = self
            .model
            .player_view_delivery
            .as_ref()
            .ok_or(KernelError::MissingPlayerViewDelivery)?
            .parse::<u64>()
            .map_err(|_| KernelError::MissingPlayerViewDelivery)?;
        if delivery == 0 {
            return Err(KernelError::MissingPlayerViewDelivery);
        }
        Ok(Some(delivery))
    }

    pub(super) fn apply_player_view(
        &mut self,
        bytes: &[u8],
        envelope_revision: u64,
    ) -> Result<(), KernelError> {
        let mut view = vizier_protocol::decode_player_view_client_at_delivery(
            bytes,
            self.last_server_sequence,
        )
        .map_err(|error| KernelError::from_frame(&error))?;
        let revision = view.revision.as_ref().expect("validated revision").value;
        let viewer = view.viewer.as_ref().expect("validated viewer").value;
        let client = view.client.as_ref().expect("validated client");
        let scope = view
            .recipient
            .as_ref()
            .expect("validated recipient")
            .header
            .as_ref()
            .expect("validated header")
            .scope
            .as_ref()
            .expect("validated scope");
        let session = self
            .negotiated
            .as_ref()
            .ok_or(KernelError::MissingNegotiatedSession)?;
        if revision != envelope_revision
            || scope.session != self.match_id
            || session
                .content
                .cardpack_hash
                .as_ref()
                .is_none_or(|h| h.value != scope.content)
            || session
                .content
                .ruleset_hash
                .as_ref()
                .is_none_or(|h| h.value != scope.rules)
            || session.content.format_policy_hash.as_ref().is_none_or(|h| {
                view.deck_context
                    .as_ref()
                    .expect("validated decks")
                    .format_policy_hash
                    != h.value
            })
            || self.model.viewer.is_some_and(|p| p != viewer)
        {
            return Err(KernelError::InvalidPlayerView);
        }
        let event = client
            .projected_event
            .as_ref()
            .expect("validated event")
            .value;
        if self.model.projection_epoch > view.projection_epoch
            || (self.model.projection_epoch == view.projection_epoch
                && (self.model.revision > revision || self.model.projected_event > event))
        {
            return Err(KernelError::StaleSnapshot);
        }
        let previous_revision = self.model.revision;
        apply_client_state(
            &mut self.model,
            client,
            revision,
            viewer,
            view.projection_epoch,
        )
        .map_err(KernelError::Render)?;
        self.player_view_text = Some(super::player_view_text::TextBinding::new(
            &view,
            &self.model,
            self.last_server_sequence,
        )?);
        self.model.player_view_delivery = Some(self.last_server_sequence.to_string());
        let recipes = view
            .text_recipes
            .iter()
            .map(|recipe| {
                (
                    recipe.object.as_ref().expect("bound recipe handle").value,
                    recipe.text.as_ref().expect("bound recipe body"),
                )
            })
            .collect::<BTreeMap<_, _>>();
        for permanent in &mut self.model.battlefield {
            permanent.ability_identity = recipes
                .get(&permanent.handle)
                .map(|recipe| format!("recipe-v1:{}", encode_hex(&recipe.encode_to_vec())));
        }
        self.unparented_decision = None;
        self.decision_parent = client.decision.as_ref().map(|d| {
            (
                d.decision.as_ref().expect("validated decision").value,
                view.decision_parent
                    .as_ref()
                    .expect("validated parent")
                    .value,
            )
        });
        self.model.decision_parent = view.decision_parent.as_ref().map(|p| p.value.to_string());
        if let Some((_, parent)) = self.decision_parent {
            // A different participant may have initiated this command. The
            // embedded authority-owned prompt is sufficient to bind its answer.
            self.observe_decision_parent(parent);
        } else if revision > previous_revision {
            // Foreign parents have no local request to acknowledge. Keep owned
            // requests until their explicit receipt, even if the view arrives first.
            self.pending_commands
                .retain(|id| self.pending_requests.contains_key(id));
            if let Some(recovery) = self.collision_recovery_command_id.take() {
                self.next_command_id = self.next_command_id.max(recovery);
            }
        }
        self.model.error = None;
        // Retain typed prompt/offer bindings from this export, not a second
        // projection or a lookup reconstructed from display labels.
        let client = view.client.take().expect("validated client");
        self.recipient_actions = Some(super::recipient_action::ActionBinding {
            delivery: self.last_server_sequence,
            viewer,
            offers: client.actions,
            decision: client.decision,
        });
        Ok(())
    }
}
