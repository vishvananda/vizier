//! Deterministic, host-independent client protocol and session kernel.

#[cfg(feature = "authoring")]
mod editor;
#[cfg(feature = "authoring")]
pub use editor::{EditorDisplayError, render_editor_snapshot};

mod decision_value;
mod intent;
mod kernel;
mod model;
mod render;

pub use intent::{
    BandInput, BlockInput, FloatingManaInput, PhaseStopInput, TargetGroupInput, TargetInput,
    UiIntent, VariableInput,
};
pub use kernel::{ClientKernel, KernelError};
pub use model::{
    ConnectionStatus, KernelEffect, KernelOutput, RenderAction, RenderComponentCandidate,
    RenderDamageInterception, RenderDecision, RenderModel, RenderObjectGroup,
    RenderObjectGroupSelection, RenderProliferate, RenderReplacement, RenderTriggerOrderCandidate,
    RenderVariableRange,
};
pub use render::RenderError;

#[cfg(test)]
mod tests;

#[cfg(feature = "wasm")]
mod wasm;
