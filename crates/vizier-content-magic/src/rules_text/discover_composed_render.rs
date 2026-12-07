//! Decode the targeted prefix and its saved discover limit from typed IR.
use super::fragments::{TokenBuilder, target_phrase};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityKind, DefinitionCatalog};
use vizier_rules::{
    ActionKind, IterationAuthority, Operation, ProposalKind, QueryKind, RegionKind, SelectorKind,
    ValueType,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("target instruction then discover");
    if ability.kind != AbilityKind::Spell {
        return Err(invalid());
    }
    let [target_group] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if !program.captures.is_empty() {
        return Err(invalid());
    }
    let [first, player] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    if player.value_type != ValueType::Player {
        return Err(invalid());
    }
    let [
        prefix @ ..,
        Operation::ApplyAction {
            kind: ActionKind::Discover,
            inputs,
            continuation_slot: Some(0),
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let [recipient, quantity] = inputs.as_slice() else {
        return Err(invalid());
    };
    if recipient != player || quantity.value_type != ValueType::Int {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if let [
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::Query {
            out,
            kind: QueryKind::TargetManaValue,
            inputs: query,
        },
        Operation::ApplyAction {
            kind: ActionKind::CounterStackObject,
            inputs: counter,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = prefix
    {
        if first != target
            || out != quantity
            || query.as_slice() != [*target]
            || counter.as_slice() != [*target]
            || target_group.minimum != 1
            || target_group.maximum != 1
        {
            return Err(invalid());
        }
        output.text("Counter target ");
        output.extend(target_phrase(catalog, target_group)?);
        output.text(". Discover X, where X is that spell's mana value.");
    } else if let [
        Operation::ConstInt { out, value },
        Operation::Select {
            out: targets,
            selector: SelectorKind::LegalTargets,
            inputs: selection,
            maximum: 1,
        },
        Operation::ForEach {
            collection,
            item,
            maximum: 1,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
    ] = prefix
    {
        let [
            Operation::Query {
                out: owner,
                kind: QueryKind::Owner,
                inputs: owners,
            },
            Operation::ResolveRegion {
                out: hand,
                kind: RegionKind::Hand,
                owner: Some(hand_owner),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: movement,
            },
        ] = operations.as_slice()
        else {
            return Err(invalid());
        };
        if first.value_type != ValueType::Ability
            || out != quantity
            || *value < 0
            || selection.as_slice() != [*first]
            || targets != collection
            || item.value_type != ValueType::Target
            || owners.as_slice() != [*item]
            || owner != hand_owner
            || movement.as_slice() != [*item, *hand, *player]
            || target_group.minimum != 0
            || target_group.maximum != 1
        {
            return Err(invalid());
        }
        output.text("Return up to one target ");
        if let crate::TargetPredicate::SourceControllerZoneCards {
            zone: crate::AbilityZone::Graveyard,
            card_types,
        } = &target_group.predicate
            && card_types.len() == crate::MAGIC_PERMANENT_CARD_TYPES.len()
            && crate::MAGIC_PERMANENT_CARD_TYPES.iter().all(|kind| {
                catalog
                    .registries
                    .card_types
                    .id_for(kind)
                    .is_some_and(|id| card_types.contains(&id))
            })
        {
            output.text("permanent card in your graveyard");
        } else {
            output.extend(target_phrase(catalog, target_group)?);
        }
        // Movement grammar uses 'from' when the domain currently lives in a zone.
        let text = output.finish();
        let mut output = TokenBuilder::default();
        for token in text {
            match token {
                RulesTextToken::Text(text) => output.text(text.replace(" in your ", " from your ")),
                token => output.token(token),
            }
        }
        output.text(format!(" to your hand. Discover {value}."));
        return Ok(output.finish());
    } else {
        return Err(invalid());
    }
    Ok(output.finish())
}
