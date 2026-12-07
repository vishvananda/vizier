//! Hideaway's exiler and payoff share one printed link group.
use crate::{AbilityDefinition, AbilityLinkRole, DefinitionCatalog};
use vizier_rules::HideawayProcedureKind;

fn kind(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> Option<HideawayProcedureKind> {
    let program = catalog.program(ability.programs.resolution?)?;
    crate::decode_hideaway(program).map(|(kind, _)| kind)
}

pub(super) fn valid(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> Option<bool> {
    let kind = kind(ability, catalog)?;
    let Some(link) = ability.link else {
        return Some(false);
    };
    Some(match kind {
        HideawayProcedureKind::Inspect => {
            link.role == AbilityLinkRole::Exiler && link.group == ability.ordinal
        }
        HideawayProcedureKind::ReturnToHand => {
            link.role == AbilityLinkRole::LinkedReference
                && catalog
                    .abilities
                    .iter()
                    .filter(|candidate| {
                        candidate.owner == ability.owner
                            && candidate.link.is_some_and(|other| {
                                other.group == link.group && other.role == AbilityLinkRole::Exiler
                            })
                            && self::kind(candidate, catalog)
                                == Some(HideawayProcedureKind::Inspect)
                    })
                    .count()
                    == 1
        }
    })
}
