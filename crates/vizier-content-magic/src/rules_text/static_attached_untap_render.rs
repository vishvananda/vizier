use super::super::SemanticTokenKind;
use super::super::fragments::{
    TokenBuilder, attached_aura_target, attached_subject, number, object_subject, source_subject,
};
use super::super::token::{
    NumberStyle, RulesTextErrorKind, RulesTextToken, TermCase, counter_text,
};
use crate::{
    AbilityDefinition, AbilitySource, BasicLandType, CardTypeId, DefinitionCatalog,
    TargetPredicate, UntapRestrictionSubject,
};

pub(super) fn canonical_attached_subject(
    predicate: &TargetPredicate,
    artifact: Option<CardTypeId>,
    creature: CardTypeId,
) -> Option<&'static str> {
    let is_unqualified_artifact_or_creature = artifact.is_some_and(|artifact| {
        matches!(
            predicate,
            TargetPredicate::PermanentTypes(card_types)
                if card_types.len() == 2
                    && card_types.contains(&artifact)
                    && card_types.contains(&creature)
        )
    });

    if is_unqualified_artifact_or_creature {
        return Some("Enchanted permanent");
    }
    if matches!(predicate, TargetPredicate::PermanentTypesOrSubtypes { card_types, subtypes }
        if !card_types.is_empty() && !subtypes.is_empty())
    {
        return Some("Enchanted permanent");
    }
    let has_creature_type = match predicate {
        TargetPredicate::PermanentTypes(card_types)
        | TargetPredicate::SourceControllerPermanentTypes(card_types)
        | TargetPredicate::PermanentTypeColors { card_types, .. } => {
            card_types.as_slice() == [creature]
        }
        TargetPredicate::PermanentCharacteristics { required_types, .. } => {
            required_types.contains(&creature)
        }
        _ => false,
    };
    has_creature_type.then_some("Enchanted creature")
}

pub(super) fn render_untap_restriction(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    subject: UntapRestrictionSubject,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let Some(result) = super::attack_history::render(catalog, face, ability, subject) {
        return result;
    }
    let mut output = TokenBuilder::default();
    match subject {
        UntapRestrictionSubject::Source => {
            output.extend(source_subject(catalog, face, ability, true));
            output.text(" doesn't untap during your untap step.");
        }
        UntapRestrictionSubject::AttachedObject => {
            let canonical_subject =
                catalog
                    .registries
                    .card_types
                    .id_for("Creature")
                    .and_then(|creature| {
                        let target = attached_aura_target(catalog, face).ok()?;
                        canonical_attached_subject(
                            &target.predicate,
                            catalog.registries.card_types.id_for("Artifact"),
                            creature,
                        )
                    });
            let has_equip = face
                .abilities
                .iter()
                .filter_map(|id| catalog.ability(*id))
                .any(|candidate| {
                    super::super::artifact_animation_render::mechanic_name(catalog, candidate)
                        == Some("attachment.equip_target_creature")
                });
            if has_equip {
                output.text("Equipped creature");
            } else if let Some(subject) = canonical_subject {
                output.text(subject);
            } else {
                output.extend(attached_subject(catalog, face, true)?);
            }
            output.text(" doesn't untap during its controller's untap step.");
        }
        UntapRestrictionSubject::SourceIfCounter { counter } => {
            output.extend(object_subject(catalog, face, true));
            output.text(" doesn't untap during your untap step if it has a ");
            output.text(counter_text(counter));
            output.text(" on it.");
        }
        UntapRestrictionSubject::AttachedObjectIfSourceCounter { counter } => {
            output.extend(attached_subject(catalog, face, true)?);
            output.text(" doesn't untap during its controller's untap step if this Aura has a ");
            output.text(counter_text(counter));
            output.text(" on it.");
        }
        UntapRestrictionSubject::CreaturePowerAtLeast { minimum_power } => {
            output.text("Creatures with power ");
            output.token(number(minimum_power, NumberStyle::Digits));
            output.text(" or greater don't untap during their controllers' untap steps.");
        }
        UntapRestrictionSubject::PermanentTypeAndColor {
            permanent_type,
            color,
        } => {
            let card_type = catalog
                .registries
                .card_types
                .id_for(permanent_type.oracle_name())
                .ok_or(RulesTextErrorKind::MissingSemanticToken(
                    SemanticTokenKind::CardType,
                ))?;
            output.token(RulesTextToken::Color(color, TermCase::Capitalized));
            output.text(" ");
            output.token(RulesTextToken::CardType(card_type, TermCase::Lowercase));
            output.text("s don't untap during their controllers' untap steps.");
        }
        UntapRestrictionSubject::PermanentTypeAndBasicLandType {
            permanent_type: _,
            land_type,
        } => {
            let subtype = catalog
                .registries
                .subtypes
                .id_for(land_type.oracle_name())
                .ok_or(RulesTextErrorKind::MissingSemanticToken(
                    SemanticTokenKind::Subtype,
                ))?;
            output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
            if land_type != BasicLandType::Plains {
                output.text("s");
            }
            output.text(" don't untap during their controllers' untap steps.");
        }
        UntapRestrictionSubject::CreatureWithoutKeyword { keyword } => {
            let keyword = catalog
                .registries
                .keywords
                .id_for(keyword.oracle_name())
                .ok_or(RulesTextErrorKind::MissingSemanticToken(
                    SemanticTokenKind::Keyword,
                ))?;
            output.text("Creatures without ");
            output.token(RulesTextToken::Keyword(keyword, TermCase::Lowercase));
            output.text(" don't untap during their controllers' untap steps.");
        }
        UntapRestrictionSubject::PermanentsWithCounter {
            counter: crate::CounterKind::Wind,
        } => {
            return Ok(vec![RulesTextToken::Text(
                "If a permanent with a wind counter on it would untap during its controller's untap step, remove all wind counters from it instead.".to_owned(),
            )]);
        }
        UntapRestrictionSubject::PermanentsWithCounter { .. } => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "printable global counter-removal untap replacement",
            ));
        }
        UntapRestrictionSubject::PermanentTypeAndKeyword {
            permanent_type,
            keyword,
        } => {
            let card_type = catalog
                .registries
                .card_types
                .id_for(permanent_type.oracle_name())
                .ok_or(RulesTextErrorKind::MissingSemanticToken(
                    SemanticTokenKind::CardType,
                ))?;
            output.token(RulesTextToken::CardType(card_type, TermCase::Capitalized));
            output.text("s with ");
            output.text(keyword.oracle_name().to_ascii_lowercase());
            output.text(" don't untap during their controllers' untap steps.");
        }
        _ => unreachable!("attack-history untap subject handled above"),
    }
    Ok(output.finish())
}

#[cfg(test)]
pub(in crate::rules_text) fn assert_packet_contracts() {
    tests::artifact_or_creature_aura_uses_the_oracle_permanent_subject();
    tests::constrained_or_single_type_aura_keeps_its_target_subject();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attached_predicate(permanent_types: Vec<CardTypeId>) -> TargetPredicate {
        TargetPredicate::PermanentTypes(permanent_types)
    }

    pub(super) fn artifact_or_creature_aura_uses_the_oracle_permanent_subject() {
        let artifact = CardTypeId::from_index(1);
        let creature = CardTypeId::from_index(2);
        let predicate = attached_predicate(vec![artifact, creature]);

        assert_eq!(
            canonical_attached_subject(&predicate, Some(artifact), creature),
            Some("Enchanted permanent")
        );
        assert_eq!(
            canonical_attached_subject(
                &attached_predicate(vec![creature, artifact]),
                Some(artifact),
                creature
            ),
            Some("Enchanted permanent")
        );
    }

    pub(super) fn constrained_or_single_type_aura_keeps_its_target_subject() {
        let artifact = CardTypeId::from_index(1);
        let creature = CardTypeId::from_index(2);
        let creature_only = attached_predicate(vec![creature]);
        let extra_types = attached_predicate(vec![artifact, creature, CardTypeId::from_index(3)]);

        assert_eq!(
            canonical_attached_subject(&creature_only, Some(artifact), creature),
            Some("Enchanted creature")
        );
        assert_eq!(
            canonical_attached_subject(&extra_types, Some(artifact), creature),
            None
        );
        for predicate in [
            attached_predicate(vec![artifact, artifact]),
            TargetPredicate::SourceControllerPermanentTypes(vec![artifact, creature]),
            TargetPredicate::Permanent,
        ] {
            assert_eq!(
                canonical_attached_subject(&predicate, Some(artifact), creature),
                None
            );
        }
        assert_eq!(
            canonical_attached_subject(
                &TargetPredicate::PermanentTypeColors {
                    card_types: vec![creature],
                    colors: vec![crate::ManaColor::Red, crate::ManaColor::Green],
                },
                None,
                creature,
            ),
            Some("Enchanted creature")
        );
    }
}
