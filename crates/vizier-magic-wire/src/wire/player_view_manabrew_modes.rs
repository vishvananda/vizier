//! Test-only, independently implemented selection boundary from the CC-BY-4.0
//! Manabrew specification. See design/player-view-manabrew-ledger.json for the
//! pinned version and attribution. This is a strict subset, not a full adapter.
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use vizier_core::{ClientCommandId, DecisionId, MatchId, PlayerId, StateRevision};
use vizier_magic::{MagicCommand, PlayerView, VisibleModeDecision, state::ModeId};

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct SelectionPrompt {
    pub prompt_id: u32,
    pub deciding_player_id: String,
    pub input: SelectionInput,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub(super) enum SelectionInput {
    #[serde(rename_all = "camelCase")]
    ChooseFromSelection {
        presentation: Presentation,
        options: Vec<SelectionOption>,
        min_total: u32,
        max_total: u32,
    },
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Presentation {
    title: String,
    targets: Vec<TargetRef>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct TargetRef {
    kind: TargetKind,
    id: String,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum TargetKind {
    Player,
    Card,
    Spell,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct SelectionOption {
    label: String,
    weight: u32,
    can_repeat: bool,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
enum Response {
    #[serde(rename_all = "camelCase")]
    Response { prompt_id: u32, action: Output },
}

#[derive(Debug, Deserialize)]
#[serde(
    tag = "type",
    content = "output",
    rename_all = "camelCase",
    deny_unknown_fields
)]
enum Output {
    ChooseFromSelection(SelectionOutput),
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
enum SelectionOutput {
    #[serde(rename_all = "camelCase")]
    SelectionDecision { chosen_indices: Vec<usize> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Fence {
    match_id: MatchId,
    viewer: PlayerId,
    revision: StateRevision,
    epoch: u64,
    parent: Option<ClientCommandId>,
    projected_event: vizier_core::EventSeq,
    decision: DecisionId,
    decision_revision: StateRevision,
}

impl Fence {
    fn new(view: &PlayerView, decision: &VisibleModeDecision) -> Self {
        Self {
            match_id: view.match_id(),
            viewer: view.view().viewer,
            revision: view.view().revision,
            epoch: view.projection_epoch(),
            parent: view.decision_parent(),
            projected_event: view.view().projected_event,
            decision: decision.id,
            decision_revision: decision.revision,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Rejection {
    MissingDecision,
    UnmappedAbort,
    Presentation,
    WrongSeat,
    Stale,
    Duplicate,
    Malformed,
    WrongPrompt,
    Cardinality,
    RepeatedOption,
    UnknownOption,
}

#[derive(Debug, Clone)]
pub(super) struct SelectionBinding {
    prompt_id: u32,
    fence: Fence,
    decision: VisibleModeDecision,
    consumed: bool,
}

pub(super) fn export_modes(
    view: &PlayerView,
    prompt_id: u32,
    title: String,
    labels: Vec<String>,
) -> Result<(SelectionPrompt, SelectionBinding), Rejection> {
    let decision = view
        .view()
        .mode
        .as_ref()
        .ok_or(Rejection::MissingDecision)?;
    if decision.authority != view.view().viewer {
        return Err(Rejection::WrongSeat);
    }
    if decision.cancelable {
        return Err(Rejection::UnmappedAbort);
    }
    if labels.len() != decision.modes.len() {
        return Err(Rejection::Presentation);
    }
    let prompt = SelectionPrompt {
        prompt_id,
        deciding_player_id: format!("p{}", decision.authority.0),
        input: SelectionInput::ChooseFromSelection {
            presentation: Presentation {
                title,
                targets: Vec::new(),
            },
            options: labels
                .into_iter()
                .map(|label| SelectionOption {
                    label,
                    weight: 1,
                    can_repeat: false,
                })
                .collect(),
            min_total: decision.minimum,
            max_total: decision.maximum,
        },
    };
    let binding = SelectionBinding {
        prompt_id,
        fence: Fence::new(view, decision),
        decision: decision.clone(),
        consumed: false,
    };
    Ok((prompt, binding))
}

impl SelectionBinding {
    pub(super) fn respond(
        &mut self,
        view: &PlayerView,
        authenticated_seat: PlayerId,
        json: &str,
    ) -> Result<MagicCommand, Rejection> {
        if authenticated_seat != self.decision.authority {
            return Err(Rejection::WrongSeat);
        }
        if self.consumed {
            return Err(Rejection::Duplicate);
        }
        let current = view.view().mode.as_ref().ok_or(Rejection::Stale)?;
        if Fence::new(view, current) != self.fence || current != &self.decision {
            return Err(Rejection::Stale);
        }
        let Response::Response {
            prompt_id,
            action:
                Output::ChooseFromSelection(SelectionOutput::SelectionDecision { chosen_indices }),
        } = serde_json::from_str(json).map_err(|_| Rejection::Malformed)?;
        if prompt_id != self.prompt_id {
            return Err(Rejection::WrongPrompt);
        }
        let modes = selected_modes(&self.decision, chosen_indices)?;
        self.consumed = true;
        Ok(MagicCommand::ChooseModes {
            decision_id: self.decision.id,
            decision_revision: self.decision.revision,
            modes,
        })
    }
}

fn selected_modes(
    decision: &VisibleModeDecision,
    indices: Vec<usize>,
) -> Result<Vec<ModeId>, Rejection> {
    let count = u32::try_from(indices.len()).map_err(|_| Rejection::Cardinality)?;
    if count < decision.minimum || count > decision.maximum {
        return Err(Rejection::Cardinality);
    }
    let mut seen = BTreeSet::new();
    indices
        .into_iter()
        .map(|index| {
            if !seen.insert(index) {
                return Err(Rejection::RepeatedOption);
            }
            decision
                .modes
                .get(index)
                .copied()
                .ok_or(Rejection::UnknownOption)
        })
        .collect()
}

#[test]
fn manabrew_nonrepeatable_selection_preserves_ids_and_multimode_limits() {
    let (_, _, player) = super::mode_game(false);
    let mut decision = player.view().mode.clone().unwrap();
    // Exercise the selection validator's general contract without claiming
    // this fixture's real engine offers a two-mode choice.
    decision.maximum = 2;
    decision.modes.swap(0, 3);
    assert_eq!(
        selected_modes(&decision, vec![0, 1]),
        Ok(vec![decision.modes[0], decision.modes[1]])
    );
    assert_eq!(
        selected_modes(&decision, vec![0, 0]),
        Err(Rejection::RepeatedOption)
    );
    assert_eq!(
        selected_modes(&decision, vec![0, 1, 2]),
        Err(Rejection::Cardinality)
    );
}
