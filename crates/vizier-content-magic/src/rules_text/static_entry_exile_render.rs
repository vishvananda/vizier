use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    counters: &[crate::CounterKind],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [first, second, third] = counters else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "three entry counter options",
        ));
    };
    let first = super::super::token::counter_text(*first);
    let second = super::super::token::counter_text(*second);
    let third = super::super::token::counter_text(*third);
    let (Some(first), Some(second), Some(third)) = (
        first.strip_suffix(" counter"),
        second.strip_suffix(" counter"),
        third.strip_suffix(" counter"),
    ) else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "counter option labels",
        ));
    };
    Ok(vec![RulesTextToken::Text(format!(
        "As this creature enters, exile X creature cards from your graveyard. If you can't, put this creature into its owner's graveyard instead of onto the battlefield. For each creature card exiled this way, this creature enters with a {first}, {second}, or {third} counter on it.",
    ))])
}
