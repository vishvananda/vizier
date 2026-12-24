//! Exhaustive domain mapping at the scalar-choice presentation boundary.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_protocol::vizier::mtg::v2 as mtg;

pub(crate) fn domain_value(value: mtg::DecisionValue) -> Option<(&'static str, u32)> {
    Some(match value.kind.as_ref()? {
        mtg::decision_value::Kind::CardName(id) => ("card_name", id.value),
        mtg::decision_value::Kind::Color(color) => ("color", u32::try_from(*color).ok()?),
        mtg::decision_value::Kind::VoteOption(index) => ("vote_option", *index),
        mtg::decision_value::Kind::CreatureType(id) => ("creature_type", id.value),
        mtg::decision_value::Kind::CounterKind(id) => ("counter_kind", id.value),
        mtg::decision_value::Kind::Player(id) => ("player", id.value),
        mtg::decision_value::Kind::LandType(land_type) => {
            ("land_type", u32::try_from(*land_type).ok()?)
        }
    })
}
