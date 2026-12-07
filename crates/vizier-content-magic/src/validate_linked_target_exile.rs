//! Separately printed linked zone-change triggers retain their exiler ordinal.
use crate::{AbilityDefinition, AbilityLinkRole, DefinitionCatalog};

pub(super) fn valid(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> Option<bool> {
    let program = catalog.program(ability.programs.resolution?)?;
    let entry = *program == crate::linked_target_exile_program::entry();
    let other_role = if entry {
        AbilityLinkRole::LinkedReference
    } else {
        AbilityLinkRole::Exiler
    };
    let peer = catalog
        .linked_ability_with_role(ability.id, other_role)
        .and_then(|id| catalog.ability(id));
    if !entry
        && (*program != crate::champion_program::leave()
            || peer
                .and_then(|a| a.programs.resolution)
                .and_then(|id| catalog.program(id))
                != Some(&crate::linked_target_exile_program::entry()))
    {
        return None;
    }
    let Some(peer) = peer else {
        return Some(false);
    };
    let Some(link) = ability.link else {
        return Some(false);
    };
    Some(
        link.role
            == if entry {
                AbilityLinkRole::Exiler
            } else {
                AbilityLinkRole::LinkedReference
            }
            && ability.owner == peer.owner
            && link.group == if entry { ability.ordinal } else { peer.ordinal }
            && crate::source_zone_trigger_contract::valid(
                catalog,
                ability,
                entry,
                program,
                usize::from(entry),
            )
            && peer.programs.resolution.and_then(|id| catalog.program(id))
                == Some(&if entry {
                    crate::champion_program::leave()
                } else {
                    crate::linked_target_exile_program::entry()
                })
            && ability.resolution_object_choice.is_none(),
    )
}
