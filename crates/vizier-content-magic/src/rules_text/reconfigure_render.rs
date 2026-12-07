//! Decode both reconfigure activations from typed programs and cost contracts.
use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::token::{RulesTextBlock, RulesTextBlockSource};
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefId, AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, ActivationTiming,
    DefinitionCatalog, TargetPredicate,
};
use vizier_rules::{ActionKind, Operation};

fn validate(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<crate::CostExprId, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("reconfigure activation");
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Activated
        || !ability.traits.contains(&AbilityTrait::Reconfigure)
        || ability.traits.contains(&AbilityTrait::Equip)
        || activation.timing != ActivationTiming::Sorcery
        || activation.taps_source
    {
        return Err(invalid());
    }
    let program = catalog
        .program(ability.programs.resolution.ok_or_else(invalid)?)
        .ok_or_else(invalid)?;
    if ability.targets.is_empty() {
        if program.operations
            != [
                Operation::ApplyAction {
                    kind: ActionKind::DetachSource,
                    inputs: vec![],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ]
        {
            return Err(invalid());
        }
    } else {
        let [target] = ability.targets.as_slice() else {
            return Err(invalid());
        };
        let creature = catalog
            .registries
            .card_types
            .id_for("Creature")
            .ok_or_else(invalid)?;
        if !matches!(&target.predicate, TargetPredicate::PermanentCharacteristics { required_types, controller: crate::TargetControllerRelation::SourceController, .. } if required_types == &[creature])
            || target.minimum != 1
            || target.maximum != 1
        {
            return Err(invalid());
        }
        let decoder = ProgramDecoder::new(program)?;
        let [target] = decoder.unique_action(ActionKind::AttachSourceToTarget)? else {
            return Err(invalid());
        };
        decoder.require_validated_target(*target)?;
    }
    let cost = activation.mana_cost.ok_or_else(invalid)?;
    catalog.cost(cost).ok_or_else(invalid)?;
    Ok(cost)
}

fn cost_tokens(
    catalog: &DefinitionCatalog,
    cost: crate::CostExprId,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let tokens = super::fragments::mana_cost_tokens(catalog, cost)?;
    if tokens.is_empty() {
        Ok(vec![RulesTextToken::ManaSymbol(
            crate::ManaSymbol::Generic(0),
        )])
    } else {
        Ok(tokens)
    }
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let cost = validate(catalog, ability)?;
    let mut output = TokenBuilder::default();
    if ability.targets.is_empty() {
        output.extend(cost_tokens(catalog, cost)?);
        output.text(": Unattach this Equipment. Activate only as a sorcery.");
    } else {
        output.text("Reconfigure ");
        output.extend(cost_tokens(catalog, cost)?);
    }
    Ok(output.finish())
}

pub(super) fn render_group(
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
    reminder: bool,
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    if !ids.iter().any(|id| {
        catalog
            .ability(*id)
            .is_some_and(|ability| ability.traits.contains(&AbilityTrait::Reconfigure))
    }) {
        return Ok(None);
    }
    let invalid = || RulesTextErrorKind::InvalidProgramShape("reconfigure ability pair");
    if ids.len() == 1 {
        return Ok(None);
    }
    let [attach, detach] = ids else {
        return Err(invalid());
    };
    let attach = catalog.ability(*attach).ok_or_else(invalid)?;
    let detach = catalog.ability(*detach).ok_or_else(invalid)?;
    let cost = validate(catalog, attach)?;
    if attach.targets.is_empty()
        || !detach.targets.is_empty()
        || attach.owner != detach.owner
        || catalog.cost(cost) != catalog.cost(validate(catalog, detach)?)
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("Reconfigure ");
    let cost_tokens = cost_tokens(catalog, cost)?;
    output.extend(cost_tokens.clone());
    if reminder {
        output.text(" (");
        output.extend(cost_tokens);
        output.text(": Attach to target creature you control; or unattach from a creature. Reconfigure only as a sorcery. While attached, this isn't a creature.)");
    }
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens: output.finish(),
    }))
}

/// Reconfigure has two separately issued activations but one printed keyword.
/// Older catalogs use one shared ordinal; newly compiled commands use adjacent
/// ordinals. The typed traits, target shapes and cost contract identify the pair.
pub(super) fn composite_group(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    candidates: &[AbilityDefId],
) -> Option<Vec<AbilityDefId>> {
    if !ability.traits.contains(&AbilityTrait::Reconfigure) || ability.targets.is_empty() {
        return None;
    }
    let companion = candidates.iter().copied().find(|candidate| {
        catalog.ability(*candidate).is_some_and(|definition| {
            definition.owner == ability.owner
                && definition.traits.contains(&AbilityTrait::Reconfigure)
                && definition.targets.is_empty()
                && (definition.ordinal == ability.ordinal
                    || Some(definition.ordinal) == ability.ordinal.checked_add(1))
        })
    })?;
    Some(vec![ability.id, companion])
}
