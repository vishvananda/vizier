fn validate_colors(values: &[i32], field: &'static str) -> Result<(), FrameError> {
    bounded(values.len(), field)?;
    let mut previous = 0;
    for value in values {
        validate_color(*value, field)?;
        if *value <= previous {
            return invalid(FrameErrorKind::DuplicateKey, field);
        }
        previous = *value;
    }
    Ok(())
}

fn validate_target(value: &mtg::ViewerTarget) -> Result<(), FrameError> {
    match required(value.kind.as_ref(), "target.kind")? {
        mtg::viewer_target::Kind::Player(value) => player(Some(value), "target.player").map(drop),
        mtg::viewer_target::Kind::Object(value) => {
            view_handle(Some(value), "target.object").map(drop)
        }
        mtg::viewer_target::Kind::Team(value) => positive_u32(value.value, "target.team").map(drop),
    }
}

#[cfg(test)]
#[path = "public_mtg_tests.rs"]
mod tests;

#[path = "public_mtg_component.rs"]
mod component;
#[path = "public_mtg_value.rs"]
mod value;
use component::{validate_component_request, validate_recipient_component_request};
use value::validate_value_request;
pub(crate) use value::{validate_object_answer, validate_tap_state_answer, validate_value_answer};
