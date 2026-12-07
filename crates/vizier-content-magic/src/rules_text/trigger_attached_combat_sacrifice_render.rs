use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, DefinitionCatalog,
    ResolutionSacrificeChooser, ResolutionSacrificeOutcome, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerPlayer, TriggerSubject,
};

use super::super::fragments::{TokenBuilder, attached_subject};
use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("attached combat damage land sacrifice");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let land = catalog.registries.card_types.id_for("Land").ok_or(
        RulesTextErrorKind::MissingSemanticToken(super::super::SemanticTokenKind::CardType),
    )?;
    let sacrifice = ability.resolution_sacrifice.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
        || trigger.event != TriggerEventKind::Damage
        || trigger.subject != TriggerSubject::AttachedCombatDamageRecipient
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.object_filter != Some(TargetPredicate::Player)
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
        || sacrifice.predicate != TargetPredicate::PermanentTypes(vec![land])
        || sacrifice.controller != TriggerPlayer::DefendingPlayer
        || sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || sacrifice.exclude_source
        || sacrifice.source_only
        || sacrifice.minimum != 1
        || sacrifice.effect_on != ResolutionSacrificeOutcome::Sacrificed
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(attached_subject(catalog, face, false)?);
    output.text(" deals combat damage to a player, that player sacrifices a ");
    output.token(RulesTextToken::CardType(
        land,
        super::super::token::TermCase::Lowercase,
    ));
    output.text(" of their choice.");
    Ok(output.finish())
}
