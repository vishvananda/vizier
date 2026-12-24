//! "Fox offering" renders from the quality of its typed sacrifice (rule 702.48).
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, AdditionalCostDefinition, TargetPredicate,
};

pub(super) fn render(
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("offering casting cost");
    if ability.kind != AbilityKind::Activated
        || ability.active_zones.zones != [AbilityZone::Hand]
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let [
        AdditionalCostDefinition::SacrificePermanent(TargetPredicate::PermanentCharacteristics {
            required_types,
            required_subtypes,
            ..
        }),
    ] = ability.additional_costs.as_slice()
    else {
        return Err(invalid());
    };
    let quality = match (required_types.as_slice(), required_subtypes.as_slice()) {
        ([kind], []) => RulesTextToken::CardType(*kind, super::token::TermCase::Canonical),
        ([], [subtype]) => RulesTextToken::Subtype(*subtype, super::token::TermCase::Canonical),
        _ => return Err(invalid()),
    };
    Ok(vec![quality, RulesTextToken::Text(" offering".to_owned())])
}
