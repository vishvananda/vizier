//! An exile/reference link is distinct from a scheduled reference/pair link.
use crate::{AbilityDefinition, AbilityLinkRole, DefinitionCatalog, StaticOperation};
use vizier_rules::{ActionKind, LinkedExileProcedureKind, Operation};

fn is_exiler(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    let [
        Operation::ValidateTarget { target, .. },
        Operation::ConstInt { out, value },
        Operation::ApplyAction {
            kind: ActionKind::ManageLinkedExile,
            inputs,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    *value == i64::from(LinkedExileProcedureKind::ImprintTarget.tag())
        && inputs.as_slice() == [*target, *out]
}

pub(super) fn valid(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> Option<bool> {
    let reference = ability.static_contributions.iter().any(|part| {
        catalog.program(part.program).is_some_and(|program| {
            matches!(
                crate::decode_static_operation(program),
                Ok(StaticOperation::GrantActivatedAbilitiesFromLinkedExile)
            )
        })
    });
    let exiler = is_exiler(ability, catalog);
    if !reference && !exiler {
        return None;
    }
    let Some(link) = ability.link else {
        return Some(false);
    };
    if exiler {
        return Some(link.role == AbilityLinkRole::Exiler && link.group == ability.ordinal);
    }
    Some(
        link.role == AbilityLinkRole::LinkedReference
            && catalog
                .abilities
                .iter()
                .filter(|candidate| {
                    candidate.owner == ability.owner
                        && candidate.link.is_some_and(|other| {
                            other.group == link.group && other.role == AbilityLinkRole::Exiler
                        })
                        && is_exiler(candidate, catalog)
                })
                .count()
                == 1,
    )
}
