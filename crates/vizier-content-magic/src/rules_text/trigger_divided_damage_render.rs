use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog,
    ResolutionSacrificeChooser, ResolutionSacrificeOutcome, SourceTapCondition, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerPlayer, TriggerSubject,
};

use super::super::fragments::TokenBuilder;
use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || {
        RulesTextErrorKind::InvalidProgramShape(
            "entry optional artifact sacrifice and divided damage",
        )
    };
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let sacrifice = ability.resolution_sacrifice.as_ref().ok_or_else(invalid)?;
    let artifact = catalog
        .registries
        .card_types
        .id_for("Artifact")
        .ok_or_else(invalid)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || !ability.additional_costs.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.object_filter != Some(TargetPredicate::PermanentTypes(vec![creature]))
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Source
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.exclude_source
        || sacrifice.predicate != TargetPredicate::PermanentTypes(vec![artifact])
        || sacrifice.controller != TriggerPlayer::AbilityController
        || sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || sacrifice.exclude_source
        || sacrifice.source_only
        || sacrifice.minimum != 0
        || sacrifice.effect_on != ResolutionSacrificeOutcome::Sacrificed
    {
        return Err(invalid());
    }
    let damage = super::super::numeric_render::render_chosen_division_damage_after_clause(
        catalog, face, ability,
    )?;
    let mut output = TokenBuilder::default();
    output.text("When this creature enters, you may sacrifice an artifact. If you do, ");
    output.extend(damage);
    Ok(output.finish())
}
