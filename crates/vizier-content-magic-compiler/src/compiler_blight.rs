//! Blight is a keyword action (CR 701.68), including an additional activation cost.
#[path = "compiler_blight_lowering.rs"]
mod lowering;
pub(super) use lowering::{lower_composed, lower_effect};
