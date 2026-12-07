//! Stateless private authoring display, separate from every client session.
use prost::Message;
use vizier_protocol::{MTG_SCHEMA_VERSION, vizier::mtg::v2::MagicViewSnapshot};

use crate::{RenderError, RenderModel};

#[derive(Debug)]
pub enum EditorDisplayError {
    Size,
    Decode(prost::DecodeError),
    Schema,
    ActionAuthority,
    Render(RenderError),
}
impl std::fmt::Display for EditorDisplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Size => "editor_display_size",
            Self::Decode(_) => "editor_display_decode",
            Self::Schema => "editor_display_schema",
            Self::ActionAuthority => "editor_display_action_authority",
            Self::Render(_) => "editor_display_render",
        })
    }
}
impl std::error::Error for EditorDisplayError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Decode(error) => Some(error),
            Self::Render(error) => Some(error),
            Self::Size | Self::Schema | Self::ActionAuthority => None,
        }
    }
}

/// Renders one bounded, private authoring snapshot without creating a session,
/// issuing effects, or accepting recipient/action authority. Uses the ordinary
/// snapshot-to-render-model converter so card facts have one presentation owner.
///
/// # Errors
/// Rejects invalid schema, malformed display facts and actionable snapshots.
pub fn render_editor_snapshot(bytes: &[u8]) -> Result<RenderModel, EditorDisplayError> {
    if bytes.len() > 2 * 1024 * 1024 {
        return Err(EditorDisplayError::Size);
    }
    let snapshot = MagicViewSnapshot::decode(bytes).map_err(EditorDisplayError::Decode)?;
    if snapshot.schema_version != MTG_SCHEMA_VERSION {
        return Err(EditorDisplayError::Schema);
    }
    if snapshot.client.as_ref().is_some_and(|client| {
        !client.actions.is_empty() || client.decision.is_some() || client.decision_source.is_some()
    }) {
        return Err(EditorDisplayError::ActionAuthority);
    }
    let mut model = RenderModel::default();
    crate::render::apply_snapshot(&mut model, &snapshot).map_err(EditorDisplayError::Render)?;
    Ok(model)
}
