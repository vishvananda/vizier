//! Verified ability templates for opening variant emblems.

use vizier_content_magic::{
    AbilityAst, AbilityZone, AdmittedCatalog, CardCompilerInput, CardSource, CatalogCompiler,
    EffectSpec, SourceTapCondition, StructuredAbility, TriggerControllerScope, TriggerEffect,
    TriggerPlayer, TriggerStep,
};
use vizier_core::{CanonicalHasher, PlayerId};
use vizier_magic::{CardPack, state::emblem::FixtureEmblem};

use super::pack_error;
use crate::ComplianceError;

/// Append the typed templates needed by this fixture's variant emblems.
///
/// # Errors
/// Refuses a duplicate template name or a template whose programs fail admission.
pub fn with_variant_emblem_templates(
    base: &CardPack,
    emblems: &[(PlayerId, FixtureEmblem)],
) -> Result<CardPack, ComplianceError> {
    let mut needs = emblems
        .iter()
        .map(|(_, emblem)| *emblem)
        .filter(|emblem| emblem.template(base).is_none())
        .collect::<Vec<_>>();
    needs.sort_by_key(|emblem| emblem.rule().0);
    needs.dedup();
    if needs.is_empty() {
        return Ok(base.clone());
    }
    let mut overlay = CanonicalHasher::new(b"vizier-variant-emblem-templates-v1");
    let inputs = needs
        .into_iter()
        .map(|emblem| template_input(emblem, &mut overlay))
        .collect::<Result<Vec<_>, _>>()?;
    let admitted =
        AdmittedCatalog::new(base.catalog(), base.ruleset()).map_err(|error| pack_error(&error))?;
    let hash = CatalogCompiler::overlay_canonical_hash(base.canonical_hash(), overlay.finish());
    let compiled = CatalogCompiler::append_execution_to_admitted_catalog(&admitted, &inputs, hash)
        .map_err(|error| pack_error(&error))?;
    CardPack::from_compiled_catalog_extending(
        base,
        compiled.catalog,
        compiled.ruleset,
        compiled.canonical_hash,
    )
    .map_err(|error| pack_error(&error))
}

fn template_input(
    emblem: FixtureEmblem,
    overlay: &mut CanonicalHasher,
) -> Result<CardCompilerInput, ComplianceError> {
    let (id, amount) = match emblem {
        FixtureEmblem::ChandraAwakenedInferno => ("80000000-0000-4000-8000-000000114401", 1),
    };
    overlay.u32(emblem.rule().0);
    overlay.bytes(id.as_bytes());
    overlay.i64(amount);
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "local_id": {
            "namespace": "80000000-0000-4000-8000-000000000001",
            "card": id,
            "revision": 1,
        },
        "name": emblem.name(),
        "layout": "emblem",
        "type_line": "",
    }))
    .map_err(|error| pack_error(&error))?;
    let trigger = super::trigger::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    let ast = AbilityAst::TriggeredEffects {
        trigger: Box::new(trigger),
        active_zones: vec![AbilityZone::Command],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::DealDamage {
                player: TriggerPlayer::AbilityController,
                amount,
            },
        }],
        duration: None,
    };
    Ok(CardCompilerInput::Structured {
        source,
        abilities: vec![StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast,
        }],
    })
}
