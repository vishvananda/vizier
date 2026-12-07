//! Squad: repeated additional costs and an entry trigger capturing that instance's count.
use crate::compiler_copy_token::{CopyTokenException, CopyTokenSpec};
use crate::{
    AbilityAst, AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec, ManaCostExpr, SquadCost,
};
use vizier_rules::Program;

pub(crate) fn squad(cost: SquadCost<ManaCostExpr>) -> AbilityAst {
    let mut ast = crate::compiler_triggers::source_zone_change_effect_ast(
        None,
        Some(crate::AbilityZone::Battlefield),
        EffectSpec::Primitive(EffectPrimitive::Copy {
            subject: EffectRecipient::Source,
            copy: CopyTokenSpec {
                token: crate::TokenSpec {
                    mana_cost: None,
                    name: "Copy Token".to_owned(),
                    transform_into: None,
                    copy_target: true,
                    entry_mode: crate::TokenEntryMode::Standard,
                    colors: Vec::new(),
                    supertypes: Vec::new(),
                    permanent_types: vec![crate::PermanentType::Creature],
                    subtypes: Vec::new(),
                    power: 0,
                    toughness: 0,
                    keywords: Vec::new(),
                    abilities: Vec::new(),
                    abilities_as_sentence: false,
                    self_reference_is_creature: false,
                },
                exception: CopyTokenException::Squad(cost),
            },
        }),
    );
    // The observer admits only paid instances; token copies have no casting elections.
    if let AbilityAst::TriggeredEffects { active_zones, .. } = &mut ast {
        *active_zones = vec![crate::AbilityZone::Battlefield];
    }
    ast
}

pub(super) fn register_capture(
    catalog: &mut vizier_content_magic::CatalogAssembler,
    spec: &AbilitySpec,
    trigger: &mut Option<vizier_content_magic::TriggerDefinition>,
) -> Result<(), crate::CatalogError> {
    let [
        EffectSpec::Primitive(EffectPrimitive::Copy {
            copy:
                CopyTokenSpec {
                    exception: CopyTokenException::Squad(cost),
                    ..
                },
            ..
        }),
    ] = spec.effects.as_slice()
    else {
        return Ok(());
    };
    let cost = match cost {
        SquadCost::Mana(cost) => {
            let id = crate::CostExprId::from_index(
                u32::try_from(catalog.cost_count())
                    .map_err(|_| crate::CatalogError::InvalidReference)?,
            );
            catalog.push_cost(cost.clone());
            SquadCost::Mana(id)
        }
        SquadCost::ExileGraveyard(count) => SquadCost::ExileGraveyard(*count),
    };
    trigger
        .as_mut()
        .ok_or(crate::CatalogError::InvalidReference)?
        .captures = vec![crate::TriggerCapture::SquadPayments(cost)];
    Ok(())
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(EffectPrimitive::Copy {
            copy:
                CopyTokenSpec {
                    exception: CopyTokenException::Squad(_),
                    ..
                },
            subject: EffectRecipient::Source,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(vizier_content_magic::squad_program::program())
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Primitive(EffectPrimitive::Copy {
        copy:
            CopyTokenSpec {
                exception: CopyTokenException::Squad(cost),
                ..
            },
        ..
    }) = effect
    else {
        return false;
    };
    hash.bytes(b"squad-source-copy-v1");
    // Binary cost-operand form inside the namespaced copy shape, not an effect tag.
    match cost {
        SquadCost::Mana(cost) => {
            hash.bool(true);
            crate::hash::hash_mana_cost(hash, cost);
        }
        SquadCost::ExileGraveyard(count) => {
            hash.bool(false);
            hash.u32(u32::from(*count));
        }
    }
    true
}

pub(super) fn finish(card: &mut crate::source::NormalizedCard, coverage: &mut crate::CardCoverage) {
    if coverage.mechanic_ids.contains("squad") {
        card.keywords.retain(|k| k != "Squad");
    } else if card.keywords.iter().any(|k| k == "Squad") {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 5,
            detail: "Squad requires its printed additional cost".to_owned(),
        });
    }
}

#[cfg(test)]
#[path = "compiler_squad_tests.rs"]
pub(crate) mod tests;
