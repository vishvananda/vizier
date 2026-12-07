//! Typed rendering shared by the base tap/restrict clause and Investigate rider.
use super::{
    decode::ProgramDecoder,
    fragments::{TokenBuilder, target_phrase},
    token::{RulesTextErrorKind, RulesTextToken, TermCase},
};
use crate::{CardTypeId, DefinitionCatalog, TargetGroupDefinition};
use vizier_rules::ActionKind;

#[derive(Clone, Copy)]
pub(super) enum TapWording {
    Sentence,
    Entry { named_subject: Option<CardTypeId> },
}

pub(super) fn append(
    catalog: &DefinitionCatalog,
    target: &TargetGroupDefinition,
    decoder: &ProgramDecoder<'_>,
    output: &mut TokenBuilder,
    wording: TapWording,
) -> Result<(), RulesTextErrorKind> {
    let invalid =
        RulesTextErrorKind::InvalidProgramShape("tap and next-controller-untap restriction");
    let [tap_target, tapped] = decoder.unique_action(ActionKind::SetObjectTapped)? else {
        return Err(invalid);
    };
    let [restricted, _] = decoder.unique_action(ActionKind::RestrictObjectUntap)? else {
        return Err(invalid);
    };
    if tap_target != restricted
        || !decoder.boolean(*tapped)?
        || decoder.action_duration(ActionKind::RestrictObjectUntap, 1)?
            != vizier_rules::CONTROLLER_UNTAP_PLACEHOLDER_DURATION
    {
        return Err(invalid);
    }
    decoder.require_validated_target(*tap_target)?;
    output.text(match wording {
        TapWording::Sentence => "Tap target ",
        TapWording::Entry { .. } => "tap target ",
    });
    output.extend(target_phrase(catalog, target)?);
    if let TapWording::Entry {
        named_subject: Some(subject),
    } = wording
    {
        output.text(". That ");
        output.token(RulesTextToken::CardType(subject, TermCase::Lowercase));
    } else {
        output.text(". It");
    }
    output.text(" doesn't untap during its controller's next untap step.");
    Ok(())
}
