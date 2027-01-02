//! The two payloads of an ability whose resolution creates two different
//! triggered abilities. The first is armed as a single one is, or by its
//! index, zero. The action that arms the second names it by its index, one.

use std::collections::BTreeSet;

use vizier_rules::{ActionKind, Capability, Operation, Program};

use crate::{
    AbilityDefinition, AbilityLinkRole, CREATED_NEXT_LINK_ROLE, CREATED_WATCH_LINK_ROLE,
    DefinitionCatalog, SECOND_CREATED_NEXT_LINK_ROLE, SECOND_CREATED_WATCH_LINK_ROLE,
};

/// Which payloads the programs of an ability arm.
#[derive(Default)]
struct Armed {
    first: bool,
    second: bool,
}

impl Armed {
    fn read(&mut self, operations: &[Operation], ones: &mut BTreeSet<u16>) {
        for operation in operations {
            if let Operation::ConstInt { out, value: 1 } = operation {
                ones.insert(out.index);
            }
            if let Operation::ApplyAction {
                kind: ActionKind::CreateDelayedTriggeredAbility,
                inputs,
                ..
            } = operation
            {
                if inputs
                    .get(3)
                    .is_some_and(|index| ones.contains(&index.index))
                {
                    self.second = true;
                } else {
                    self.first = true;
                }
            }
            for block in vizier_rules::register_flow::blocks(operation) {
                self.read(block, ones);
            }
        }
    }
}

fn armed(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> Armed {
    let creates = Capability::CoreAction(ActionKind::CreateDelayedTriggeredAbility);
    let modes = ability
        .mode_choice
        .iter()
        .flat_map(|choice| &choice.modes)
        .map(|mode| mode.program);
    let mut armed = Armed::default();
    for program in ability
        .programs
        .resolution
        .into_iter()
        .chain(modes)
        .filter_map(|id| catalog.program(id))
        .filter(|program| program.required_capabilities.contains(&creates))
    {
        armed.read(&program.operations, &mut BTreeSet::new());
    }
    armed
}

/// Whether two payloads are one ability under two names.
fn same(catalog: &DefinitionCatalog, first: &AbilityDefinition, other: &AbilityDefinition) -> bool {
    let program = |ability: &AbilityDefinition| -> Option<&Program> {
        ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
    };
    first.trigger == other.trigger
        && first.targets == other.targets
        && program(first) == program(other)
}

/// Refuse an index without a payload, a second payload without its creator or
/// that no action arms, and one payload under two roles.
pub(super) fn valid(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let second_role = |role: AbilityLinkRole| {
        role == SECOND_CREATED_WATCH_LINK_ROLE || role == SECOND_CREATED_NEXT_LINK_ROLE
    };
    let members = |group: u32| {
        catalog
            .indexes
            .link_group(ability.owner, group)
            .iter()
            .filter_map(move |id| catalog.ability(*id))
    };
    if let Some(link) = ability.link
        && second_role(link.role)
    {
        return members(link.group).any(|member| {
            member
                .link
                .is_some_and(|link| link.role == AbilityLinkRole::LinkedReference)
        });
    }
    let armed = armed(catalog, ability);
    let creator = ability
        .link
        .filter(|link| link.role == AbilityLinkRole::LinkedReference);
    // Only a creator looks through its group, which is all of the cost.
    let Some(link) = creator else {
        return !armed.second;
    };
    let with_role = |wanted: &dyn Fn(AbilityLinkRole) -> bool| {
        members(link.group)
            .filter(|member| member.link.is_some_and(|link| wanted(link.role)))
            .collect::<Vec<_>>()
    };
    match with_role(&second_role).as_slice() {
        [] => !armed.second,
        [second] => {
            let firsts = with_role(&|role| {
                role == CREATED_WATCH_LINK_ROLE || role == CREATED_NEXT_LINK_ROLE
            });
            matches!(firsts.as_slice(), [first] if !same(catalog, first, second))
                && armed.first
                && armed.second
        }
        _ => false,
    }
}
