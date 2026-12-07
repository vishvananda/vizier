//! Exhaustive rules-text provenance for recipient projections.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::VisibleRulesTextProvenance;
use crate::state::Representation;
use vizier_content_magic::RulesTextBlockSource;

pub(in crate::game) fn rules_text_provenance(
    catalog: &vizier_content_magic::DefinitionCatalog,
    state: &crate::state::ObjectState,
    source: &RulesTextBlockSource,
) -> VisibleRulesTextProvenance {
    let card_like = match &state.representation {
        Representation::CardLike(card_like) => card_like,
        Representation::Ability { .. }
        | Representation::InherentAbility(_)
        | Representation::Emblem { .. } => return VisibleRulesTextProvenance::Granted,
    };
    let copied = |ability| {
        card_like
            .copy
            .as_ref()
            .is_some_and(|copy| copy.copiable.abilities.contains(&ability))
    };
    let printed = |ability| {
        catalog
            .face(card_like.face.face)
            .is_some_and(|face| face.abilities.contains(&ability))
    };
    match source {
        RulesTextBlockSource::MixedClause {
            keywords,
            abilities,
        } => {
            if card_like.copy.as_ref().is_some_and(|copy| {
                abilities.iter().copied().all(copied)
                    && keywords
                        .iter()
                        .all(|keyword| copy.copiable.keywords.contains(keyword))
            }) {
                VisibleRulesTextProvenance::Copied
            } else if catalog.face(card_like.face.face).is_some_and(|face| {
                abilities.iter().copied().all(printed)
                    && keywords
                        .iter()
                        .all(|keyword| face.keywords.contains(keyword))
            }) {
                VisibleRulesTextProvenance::Printed
            } else {
                VisibleRulesTextProvenance::Granted
            }
        }
        RulesTextBlockSource::Escape(face)
        | RulesTextBlockSource::Sneak(face)
        | RulesTextBlockSource::Disturb(face)
        | RulesTextBlockSource::ConvertedCast(face)
        | RulesTextBlockSource::Gift(face)
        | RulesTextBlockSource::Flashback(face)
        | RulesTextBlockSource::Harmonize(face)
        | RulesTextBlockSource::Freerunning(face)
        | RulesTextBlockSource::Prowl(face)
        | RulesTextBlockSource::Spectacle(face)
        | RulesTextBlockSource::Mayhem(face)
        | RulesTextBlockSource::Suspend(face)
        | RulesTextBlockSource::Madness(face)
        | RulesTextBlockSource::Miracle(face)
        | RulesTextBlockSource::Splice(face)
        | RulesTextBlockSource::Mutate(face)
        | RulesTextBlockSource::GraveyardDiscard(face)
            if card_like.face.face == *face =>
        {
            if card_like.copy.is_some() {
                VisibleRulesTextProvenance::Copied
            } else {
                VisibleRulesTextProvenance::Printed
            }
        }
        RulesTextBlockSource::Prototype(face) => {
            if catalog.face(card_like.face.face).is_some_and(|current| {
                vizier_content_magic::prototype_face(catalog, current.card)
                    .is_some_and(|prototype| prototype.id == *face)
            }) {
                if card_like.copy.is_some() {
                    VisibleRulesTextProvenance::Copied
                } else {
                    VisibleRulesTextProvenance::Printed
                }
            } else {
                VisibleRulesTextProvenance::Granted
            }
        }
        RulesTextBlockSource::SplitDivider(_) => VisibleRulesTextProvenance::Printed,
        RulesTextBlockSource::Ability(ability) if copied(*ability) => {
            VisibleRulesTextProvenance::Copied
        }
        RulesTextBlockSource::Ability(ability) if printed(*ability) => {
            VisibleRulesTextProvenance::Printed
        }
        RulesTextBlockSource::AbilityGroup(abilities) if abilities.iter().copied().all(copied) => {
            VisibleRulesTextProvenance::Copied
        }
        RulesTextBlockSource::AbilityGroup(abilities) if abilities.iter().copied().all(printed) => {
            VisibleRulesTextProvenance::Printed
        }
        RulesTextBlockSource::IntrinsicKeywords(keywords) => {
            if let Some(copy) = &card_like.copy {
                if keywords
                    .iter()
                    .all(|keyword| copy.copiable.keywords.contains(keyword))
                {
                    VisibleRulesTextProvenance::Copied
                } else {
                    VisibleRulesTextProvenance::Granted
                }
            } else if catalog
                .face(card_like.face.face)
                .and_then(|face| catalog.card(face.card))
                .is_some_and(|card| {
                    keywords
                        .iter()
                        .all(|keyword| card.keywords.contains(keyword))
                })
            {
                VisibleRulesTextProvenance::Printed
            } else {
                VisibleRulesTextProvenance::Granted
            }
        }
        RulesTextBlockSource::ExactSource(_)
        | RulesTextBlockSource::CastingRestriction(_)
        | RulesTextBlockSource::CommanderPermission(_)
        | RulesTextBlockSource::UnlimitedCopies(_)
        | RulesTextBlockSource::Buyback(_)
        | RulesTextBlockSource::Kicker(_)
        | RulesTextBlockSource::Gift(_)
        | RulesTextBlockSource::Escape(_)
        | RulesTextBlockSource::Sneak(_)
        | RulesTextBlockSource::Disturb(_)
        | RulesTextBlockSource::ConvertedCast(_)
        | RulesTextBlockSource::Flashback(_)
        | RulesTextBlockSource::Harmonize(_)
        | RulesTextBlockSource::Freerunning(_)
        | RulesTextBlockSource::Prowl(_)
        | RulesTextBlockSource::Spectacle(_)
        | RulesTextBlockSource::Mayhem(_)
        | RulesTextBlockSource::Suspend(_)
        | RulesTextBlockSource::Madness(_)
        | RulesTextBlockSource::Miracle(_)
        | RulesTextBlockSource::Splice(_)
        | RulesTextBlockSource::Mutate(_)
        | RulesTextBlockSource::GraveyardDiscard(_)
        | RulesTextBlockSource::Ability(_)
        | RulesTextBlockSource::AbilityGroup(_) => VisibleRulesTextProvenance::Granted,
    }
}
