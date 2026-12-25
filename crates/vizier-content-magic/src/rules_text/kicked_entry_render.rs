//! Render only the decoded typed entry replacement, with no Oracle sidecar.
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr, StaticOperation};

/// The tokens of the entry sentence and the ordinal of the ability that it
/// quotes, which the caller renders.
pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<(Vec<RulesTextToken>, Option<u32>), RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("kicked entry counters");
    let program = ability
        .programs
        .replacement
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let StaticOperation::EntersWithCountersIfKicked {
        counter,
        count,
        keyword,
        ability: granted,
    } = crate::decode_static_operation(program).map_err(|_| invalid())?
    else {
        return Err(invalid());
    };
    let mut tokens = super::static_render::render_entry_counters(
        catalog,
        face,
        counter,
        &NumberExpr::Constant(i64::from(count)),
    );
    // The shared entry renderer starts with the typed object subject. Keep
    // that vocabulary, then replace only its entry lead.
    let Some(RulesTextToken::Text(first)) = tokens.first_mut() else {
        return Err(invalid());
    };
    "If this ".clone_into(first);
    let lead = tokens
        .iter_mut()
        .find_map(|token| match token {
            RulesTextToken::Text(text) if text.starts_with(" enters with ") => Some(text),
            _ => None,
        })
        .ok_or_else(invalid)?;
    *lead = lead.replacen(" enters with ", " was kicked, it enters with ", 1);
    if let Some(keyword) = keyword {
        let Some(RulesTextToken::Text(last)) = tokens.last_mut() else {
            return Err(invalid());
        };
        *last = last.strip_suffix('.').ok_or_else(invalid)?.to_owned()
            + " and with "
            + &keyword.oracle_name().to_ascii_lowercase()
            + ".";
    }
    Ok((tokens, granted))
}
