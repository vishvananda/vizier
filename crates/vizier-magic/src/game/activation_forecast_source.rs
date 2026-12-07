//! Retain the information publicly named by a forecast activation.
use super::RegularActivationCommit;
use crate::state::{ObjectReference, RulesSource, TypedValue};

pub(super) fn retain(commit: &mut RegularActivationCommit) -> bool {
    let Some(snapshot) = commit.source_plan.forecast_source else {
        return false;
    };
    let source = ObjectReference::LastKnown(snapshot);
    let before = RulesSource::Object(commit.ability_source.clone());
    let after = RulesSource::Object(source.clone());
    commit.cost = commit
        .cost
        .try_map_sources(|value| {
            Ok::<_, std::convert::Infallible>(if *value == before {
                after.clone()
            } else {
                value.clone()
            })
        })
        .expect("infallible source rebinding");
    for value in &mut commit.captured {
        if *value == TypedValue::Object(commit.ability_source.clone()) {
            *value = TypedValue::Object(source.clone());
        }
    }
    commit.ability_source = source;
    true
}
