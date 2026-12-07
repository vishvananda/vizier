use super::token::RulesTextToken;
use crate::LandwalkLandQuality;

pub(super) fn render_land_quality(quality: LandwalkLandQuality) -> Vec<RulesTextToken> {
    vec![RulesTextToken::Text(quality.oracle_name().to_owned())]
}

pub(super) fn render(subtype: &str) -> Vec<RulesTextToken> {
    vec![RulesTextToken::Text(format!("{subtype}walk"))]
}

pub(super) fn render_snow(subtype: &str) -> Vec<RulesTextToken> {
    vec![RulesTextToken::Text(format!(
        "Snow {}walk",
        subtype.to_ascii_lowercase()
    ))]
}
