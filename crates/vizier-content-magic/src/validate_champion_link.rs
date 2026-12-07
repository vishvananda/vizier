//! Both champion triggers must refer to the same printed keyword instance.
use crate::{AbilityDefinition, AbilityLinkRole, DefinitionCatalog};
pub(super) fn valid(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> Option<bool> {
    let program = catalog.program(ability.programs.resolution?)?;
    let entry = *program == crate::champion_program::entry();
    if !entry && *program != crate::champion_program::leave() {
        return None;
    }
    let Some(link) = ability.link else {
        return Some(false);
    };
    Some(
        link.group == ability.ordinal
            && link.role
                == if entry {
                    AbilityLinkRole::Exiler
                } else {
                    AbilityLinkRole::LinkedReference
                }
            && catalog
                .abilities
                .iter()
                .filter(|other| {
                    other.owner == ability.owner
                        && other.ordinal == ability.ordinal
                        && other.id != ability.id
                        && other.link.is_some_and(|other| {
                            other.group == link.group
                                && other.role
                                    == if entry {
                                        AbilityLinkRole::LinkedReference
                                    } else {
                                        AbilityLinkRole::Exiler
                                    }
                        })
                        && other.programs.resolution.and_then(|id| catalog.program(id))
                            == Some(&if entry {
                                crate::champion_program::leave()
                            } else {
                                crate::champion_program::entry()
                            })
                })
                .count()
                == 1,
    )
}
