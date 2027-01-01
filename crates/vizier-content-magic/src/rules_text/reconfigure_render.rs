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

#[derive(Clone, Copy)]
enum Payment {
    Mana(crate::CostExprId),
    Energy(u16),
}

fn validate(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Payment, RulesTextErrorKind> {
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
    match (activation.mana_cost, ability.additional_costs.as_slice()) {
        (Some(cost), []) if catalog.cost(cost).is_some() => Ok(Payment::Mana(cost)),
        (
            Some(mana),
            [
                crate::AdditionalCostDefinition::PayPlayerCounters {
                    counter: crate::CounterKind::Energy,
                    count,
                },
            ],
        ) if *count > 0
            // An activation with no mana component keeps an empty cost.
            && catalog.cost(mana).is_some_and(|mana| mana.symbols.is_empty()) =>
        {
            Ok(Payment::Energy(*count))
        }
        _ => Err(invalid()),
    }
}

fn cost_tokens(
    catalog: &DefinitionCatalog,
    cost: Payment,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mana = match cost {
        Payment::Mana(id) => id,
        Payment::Energy(count) => {
            return Ok(vec![RulesTextToken::Text("{E}".repeat(usize::from(count)))]);
        }
    };
    let tokens = super::fragments::mana_cost_tokens(catalog, mana)?;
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
        if matches!(cost, Payment::Energy(_)) {
            output.text("Pay ");
        }
        output.extend(cost_tokens(catalog, cost)?);
        output.text(": Unattach this Equipment. Activate only as a sorcery.");
    } else {
        output.text(match cost {
            Payment::Mana(_) => "Reconfigure ",
            Payment::Energy(_) => "Reconfigure—Pay ",
        });
        output.extend(cost_tokens(catalog, cost)?);
        if matches!(cost, Payment::Energy(_)) {
            output.text(".");
        }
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
    let pair = |attach, detach| {
        let attach = catalog.ability(attach).ok_or_else(invalid)?;
        let detach = catalog.ability(detach).ok_or_else(invalid)?;
        if attach.targets.is_empty() || !detach.targets.is_empty() || attach.owner != detach.owner {
            return Err(invalid());
        }
        let cost = validate(catalog, attach)?;
        let same = match (cost, validate(catalog, detach)?) {
            (Payment::Mana(left), Payment::Mana(right)) => {
                catalog.cost(left) == catalog.cost(right)
            }
            (Payment::Energy(left), Payment::Energy(right)) => left == right,
            (Payment::Mana(_), Payment::Energy(_)) | (Payment::Energy(_), Payment::Mana(_)) => {
                false
            }
        };
        same.then_some(cost).ok_or_else(invalid)
    };
    let mut output = TokenBuilder::default();
    let (cost_tokens, choice) = match ids {
        [attach, detach] => {
            let cost = pair(*attach, *detach)?;
            if !matches!(cost, Payment::Mana(_)) {
                return Err(invalid());
            }
            output.text("Reconfigure ");
            (cost_tokens(catalog, cost)?, false)
        }
        [attach, detach, other_attach, other_detach] => {
            let mana = pair(*attach, *detach)?;
            let energy = pair(*other_attach, *other_detach)?;
            if !matches!((mana, energy), (Payment::Mana(_), Payment::Energy(_)))
                || catalog.ability(*attach).ok_or_else(invalid)?.owner
                    != catalog.ability(*other_attach).ok_or_else(invalid)?.owner
            {
                return Err(invalid());
            }
            output.text("Reconfigure—");
            let mut tokens = TokenBuilder::default();
            tokens.text("Pay ");
            tokens.extend(cost_tokens(catalog, mana)?);
            tokens.text(" or ");
            tokens.extend(cost_tokens(catalog, energy)?);
            (tokens.finish(), true)
        }
        _ => return Err(invalid()),
    };
    output.extend(cost_tokens.clone());
    if choice {
        output.text(".");
    }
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
    let mut ids = vec![ability.id, companion];
    // The mana pair is followed by the other cost, if present. A second
    // ordinary reconfigure keyword would itself start with mana.
    if let Some(next) = ability.ordinal.checked_add(2)
        && let Some(last) = next.checked_add(1)
        && let Some(other) = candidates.iter().copied().find(|candidate| {
            catalog.ability(*candidate).is_some_and(|part| {
                part.owner == ability.owner
                    && part.ordinal == next
                    && !part.targets.is_empty()
                    && part.traits.contains(&AbilityTrait::Reconfigure)
                    && !part.additional_costs.is_empty()
            })
        })
        && let Some(detach) = candidates.iter().copied().find(|candidate| {
            catalog.ability(*candidate).is_some_and(|part| {
                part.owner == ability.owner
                    && part.ordinal == last
                    && part.targets.is_empty()
                    && part.traits.contains(&AbilityTrait::Reconfigure)
            })
        })
    {
        ids.extend([other, detach]);
    }
    Some(ids)
}
