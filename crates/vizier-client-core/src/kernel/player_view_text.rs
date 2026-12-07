//! Derived text updates the common render model; it never changes protocol state.
use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use vizier_protocol::vizier::recipient::v1::PlayerView;

use super::{ClientKernel, ConnectionStatus, KernelEffect, KernelError, KernelOutput, encode_hex};
use crate::model::{RenderModel, RenderRulesTextBlock};

const MAXIMUM_TEXT_BYTES: usize = 1024 * 1024;

#[derive(Clone)]
pub(super) struct TextBinding {
    delivery: String,
    objects: Vec<String>,
    triggers: Vec<u32>,
}

impl TextBinding {
    pub(super) fn new(
        view: &PlayerView,
        model: &RenderModel,
        delivery: u64,
    ) -> Result<Self, KernelError> {
        let permitted = model
            .battlefield
            .iter()
            .filter(|p| !p.face_down)
            .map(|p| p.handle)
            .chain(
                model
                    .stack
                    .iter()
                    .filter(|p| !p.face_down)
                    .map(|p| p.handle),
            )
            .collect::<BTreeSet<_>>();
        let objects = view
            .text_recipes
            .iter()
            .map(|recipe| {
                let handle = recipe
                    .object
                    .as_ref()
                    .ok_or(KernelError::InvalidPlayerView)?
                    .value;
                if !permitted.contains(&handle) || recipe.text.is_none() {
                    return Err(KernelError::InvalidPlayerView);
                }
                Ok(handle.to_string())
            })
            .collect::<Result<Vec<_>, _>>()?;
        let candidates = model
            .decision
            .as_ref()
            .map(|d| {
                d.trigger_order
                    .iter()
                    .map(|c| c.option_id)
                    .collect::<BTreeSet<_>>()
            })
            .unwrap_or_default();
        let triggers = view
            .trigger_text_recipes
            .iter()
            .map(|recipe| {
                if recipe.text.is_none() || !candidates.contains(&recipe.candidate_id) {
                    return Err(KernelError::InvalidPlayerView);
                }
                Ok(recipe.candidate_id)
            })
            .collect::<Result<Vec<_>, _>>()?;
        if objects.iter().collect::<BTreeSet<_>>().len() != objects.len()
            || triggers.iter().collect::<BTreeSet<_>>().len() != triggers.len()
        {
            return Err(KernelError::InvalidPlayerView);
        }
        Ok(Self {
            delivery: delivery.to_string(),
            objects,
            triggers,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TextResult {
    schema_version: u32,
    root_epoch: String,
    match_id: String,
    viewer: u32,
    revision: String,
    projected_event: String,
    projection_epoch: String,
    cardpack_hash: String,
    objects: Vec<ObjectText>,
    triggers: Vec<TriggerText>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ObjectText {
    handle: String,
    rules_text: Vec<RenderRulesTextBlock>,
    rules_text_complete: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TriggerText {
    option_id: u32,
    rules_text: Vec<RenderRulesTextBlock>,
    rules_text_complete: bool,
}

impl ClientKernel {
    /// Applies recipient-worker text to the exact accepted view's render model.
    /// `delivery` comes from `AcceptedPlayerView`; `root_epoch` comes from the
    /// same worker load used by preparation. Neither field is game authority.
    ///
    /// # Errors
    /// Rejects expired deliveries, mismatched identities, malformed or oversized
    /// text and entries outside that view's permitted recipes. Rejection is atomic.
    pub fn apply_player_view_text(
        &mut self,
        delivery: &str,
        root_epoch: &str,
        bytes: &[u8],
    ) -> Result<KernelOutput, KernelError> {
        let invalid = KernelError::InvalidPlayerViewText;
        let binding = self.player_view_text.as_ref().ok_or(invalid)?;
        if self.model.connection != ConnectionStatus::Active
            || binding.delivery != delivery
            || bytes.len() > MAXIMUM_TEXT_BYTES
            || !canonical_epoch(root_epoch)
        {
            return Err(KernelError::InvalidPlayerViewText);
        }
        let text: TextResult =
            serde_json::from_slice(bytes).map_err(|_| KernelError::InvalidPlayerViewText)?;
        if text.schema_version != 1
            || text.root_epoch != root_epoch
            || text.match_id != encode_hex(&self.match_id)
            || Some(text.viewer) != self.model.viewer
            || text.revision != self.model.revision.to_string()
            || text.projected_event != self.model.projected_event.to_string()
            || text.projection_epoch != self.model.projection_epoch.to_string()
            || Some(&text.cardpack_hash) != self.model.cardpack_hash.as_ref()
            || text
                .objects
                .iter()
                .map(|o| &o.handle)
                .ne(binding.objects.iter())
            || text
                .triggers
                .iter()
                .map(|t| t.option_id)
                .ne(binding.triggers.iter().copied())
            || text.objects.iter().any(|o| !valid_blocks(&o.rules_text))
            || text.triggers.iter().any(|t| !valid_blocks(&t.rules_text))
        {
            return Err(KernelError::InvalidPlayerViewText);
        }
        // Validate the complete result before changing any presentation fields.
        let mut objects = text
            .objects
            .into_iter()
            .map(|entry| {
                entry
                    .handle
                    .parse::<u64>()
                    .map(|handle| (handle, entry))
                    .map_err(|_| KernelError::InvalidPlayerViewText)
            })
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        for object in &mut self.model.battlefield {
            if let Some(entry) = objects.remove(&object.handle) {
                object.rules_text = entry.rules_text;
                object.rules_text_complete = entry.rules_text_complete;
            }
        }
        for object in &mut self.model.stack {
            if let Some(entry) = objects.remove(&object.handle) {
                object.rules_text = entry.rules_text;
                object.rules_text_complete = entry.rules_text_complete;
            }
        }
        let mut triggers = text
            .triggers
            .into_iter()
            .map(|t| (t.option_id, t))
            .collect::<BTreeMap<_, _>>();
        if let Some(decision) = &mut self.model.decision {
            for candidate in &mut decision.trigger_order {
                if let Some(entry) = triggers.remove(&candidate.option_id) {
                    candidate.rules_text = entry.rules_text;
                    candidate.rules_text_complete = entry.rules_text_complete;
                }
            }
        }
        Ok(self.output(vec![KernelEffect::Render]))
    }
}

fn canonical_epoch(value: &str) -> bool {
    value
        .parse::<u64>()
        .is_ok_and(|epoch| epoch != 0 && epoch.to_string() == value)
}
fn valid_blocks(blocks: &[RenderRulesTextBlock]) -> bool {
    blocks.len() <= 256
        && blocks.iter().all(|block| {
            matches!(block.provenance.as_str(), "printed" | "copied" | "granted")
                && block.tokens.len() <= 4096
                && block.tokens.iter().all(|token| {
                    matches!(
                        token.kind.as_str(),
                        "text"
                            | "mana_symbol"
                            | "tap_symbol"
                            | "number"
                            | "card_name"
                            | "keyword"
                            | "card_type"
                            | "subtype"
                            | "color"
                            | "zone"
                            | "player_reference"
                            | "counter"
                    )
                })
        })
}
