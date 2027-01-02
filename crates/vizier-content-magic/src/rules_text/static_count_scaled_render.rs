use super::RulesTextErrorKind;
use super::{RulesTextToken, TokenBuilder};
use crate::CharacteristicCount;
#[path = "static_count_scaled_graveyard_render.rs"]
mod graveyard;

#[path = "static_count_scaled_attached_aura_equipment.rs"]
mod attached_aura_equipment;
#[path = "static_count_scaled_attached_creatures_render.rs"]
mod attached_creatures;

pub(super) fn render(
    catalog: &crate::DefinitionCatalog,
    operation: crate::StaticOperation,
    selector: Option<&crate::StaticSelectorDefinition>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let Some(tokens) = attached_creatures::render(catalog, &operation, selector)? {
        return Ok(tokens);
    }
    match operation {
        crate::StaticOperation::ModifyPowerToughnessByCount {
            count,
            subject_count,
            power,
            toughness,
        } => {
            if let Some(rendered) = attached_aura_equipment::render(
                catalog,
                count,
                subject_count,
                power,
                toughness,
                selector,
            )? {
                return Ok(rendered);
            }
            if let Some(rendered) = super::attached_graveyard_count::render(
                catalog,
                count,
                subject_count,
                power,
                toughness,
                selector,
            )? {
                return Ok(rendered);
            }
            if let Some(rendered) =
                graveyard::render(catalog, count, subject_count, power, toughness, selector)?
            {
                return Ok(rendered);
            }
            if matches!(
                count,
                CharacteristicCount::SourceControllerEnchantments
                    | CharacteristicCount::SourceControllerSwamps
            ) {
                let invalid = || {
                    RulesTextErrorKind::InvalidProgramShape("attached enchantment count subject")
                };
                let selected = selector.ok_or_else(invalid)?;
                let creature = catalog
                    .registries
                    .card_types
                    .id_for("Creature")
                    .ok_or_else(invalid)?;
                let expected = crate::StaticSelectorDefinition {
                    permanent_types: vec![creature],
                    type_match: crate::StaticTypeMatch::Any,
                    excluded_permanent_types: Vec::new(),
                    subtypes: Vec::new(),
                    supertype: None,
                    color: None,
                    color_negated: false,
                    controller: crate::StaticControllerScope::Any,
                    tapped: None,
                    source_tapped: None,
                    object_filter: None,
                    attacking: false,
                    blocking: false,
                    object_relation: crate::StaticObjectRelation::AttachedToSource,
                    predicate: None,
                };
                if subject_count || selected != &expected {
                    return Err(invalid());
                }
                let counted = match count {
                    CharacteristicCount::SourceControllerSwamps => "Swamp",
                    CharacteristicCount::SourceControllerEnchantments => "enchantment",
                    _ => return Err(invalid()),
                };
                return Ok(vec![RulesTextToken::Text(format!(
                    "Enchanted creature gets {power:+}/{toughness:+} for each {counted} you control."
                ))]);
            }
            if count == CharacteristicCount::SourceControllerHandSize {
                let invalid =
                    || RulesTextErrorKind::InvalidProgramShape("attached hand-size modifier");
                let selected = selector.ok_or_else(invalid)?;
                let creature = catalog
                    .registries
                    .card_types
                    .id_for("Creature")
                    .ok_or_else(invalid)?;
                let expected = crate::StaticSelectorDefinition {
                    permanent_types: vec![creature],
                    type_match: crate::StaticTypeMatch::Any,
                    excluded_permanent_types: Vec::new(),
                    subtypes: Vec::new(),
                    supertype: None,
                    color: None,
                    color_negated: false,
                    controller: crate::StaticControllerScope::Any,
                    tapped: None,
                    source_tapped: None,
                    object_filter: None,
                    attacking: false,
                    blocking: false,
                    object_relation: crate::StaticObjectRelation::AttachedToSource,
                    predicate: None,
                };
                if selected != &expected {
                    return Err(invalid());
                }
                let text = match (subject_count, power, toughness) {
                    (false, -1, -1) => {
                        "Enchanted creature gets -X/-X, where X is the number of cards in your hand."
                    }
                    (true, 1, 1) => {
                        "Enchanted creature gets +1/+1 for each card in its controller's hand."
                    }
                    _ => return Err(invalid()),
                };
                return Ok(vec![RulesTextToken::Text(text.to_owned())]);
            }
            if count == CharacteristicCount::OwnBushidoValue && !subject_count {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "bushido count subject",
                ));
            }
            if let Some(phrase) = match count {
                CharacteristicCount::OtherCreaturesSharingCreatureType => {
                    Some("other creature on the battlefield that shares a creature type with it")
                }
                CharacteristicCount::OtherControlledCreaturesSharingName => {
                    Some("other creature you control with the same name as that creature")
                }
                CharacteristicCount::AttachedEquipment => Some("Equipment attached to it"),
                CharacteristicCount::OwnColors => Some("of its colors"),
                CharacteristicCount::OwnBushidoValue => Some("point of bushido it has"),
                CharacteristicCount::OwnManaSymbols(_)
                | CharacteristicCount::ControllerGraveyardManaSymbols(_)
                | CharacteristicCount::ControllerPermanentManaSymbols(_)
                | CharacteristicCount::CraftedMaterialColors
                | CharacteristicCount::SourceControllerColors
                | CharacteristicCount::SourceControllerColor(_)
                | CharacteristicCount::SourceControllerMonocolor(_)
                | CharacteristicCount::CraftedMaterialColor(_)
                | CharacteristicCount::BattlefieldCreaturesNamedSource
                | CharacteristicCount::SourceControllerCreatures
                | CharacteristicCount::SourceControllerNonWallCreatures
                | CharacteristicCount::SourceControllerSwamps
                | CharacteristicCount::SourceControllerOrAttackingDefenderForests
                | CharacteristicCount::OpponentsArtifacts
                | CharacteristicCount::SourceControllerArtifacts
                | CharacteristicCount::SourceControllerEnchantments
                | CharacteristicCount::ChosenPlayerCreatures
                | CharacteristicCount::AllGraveyardCreatureCards
                | CharacteristicCount::AllGraveyardCards
                | CharacteristicCount::SourceControllerGraveyardCards
                | CharacteristicCount::OpponentsSwamps
                | CharacteristicCount::OpponentsWhiteNontokenPermanentsAndGraveyardCards
                | CharacteristicCount::ActivePlayerChosenColorNontokenPermanents
                | CharacteristicCount::ManaSpentToCast
                | CharacteristicCount::SourceControllerForests
                | CharacteristicCount::SourceControllerLands
                | CharacteristicCount::SourceControllerSnowLands
                | CharacteristicCount::SourceControllerBasicLandTypes
                | CharacteristicCount::AllGraveyardArtifactCards
                | CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards
                | CharacteristicCount::AllGraveyardCardTypes
                | CharacteristicCount::SourceControllerGraveyardCreatureCards
                | CharacteristicCount::SourceControllerHandSize
                | CharacteristicCount::AttachedAurasAndEquipment => None,
            } {
                return Ok(vec![RulesTextToken::Text(format!(
                    "{power:+}/{toughness:+} for each {phrase}"
                ))]);
            }
            power_toughness(count, power, toughness)
        }
        crate::StaticOperation::ModifyPowerToughnessByOtherControlledSubtype {
            subtype,
            power,
            toughness,
        } => super::super::selected_count_render::render(catalog, &subtype, power, toughness),
        _ => Err(RulesTextErrorKind::InvalidProgramShape("scaled modifier")),
    }
}

pub(super) fn power_toughness(
    count: CharacteristicCount,
    power: i64,
    toughness: i64,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let (prefix, counted) = match count {
        CharacteristicCount::SourceControllerBasicLandTypes => {
            ("Domain — ", "basic land type among lands you control")
        }
        CharacteristicCount::SourceControllerArtifacts => ("", "artifact you control"),
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "count-scaled modifier",
            ));
        }
    };
    let mut output = TokenBuilder::default();
    output.text(format!(
        "{prefix}This creature gets {power:+}/{toughness:+} for each {counted}."
    ));
    Ok(output.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_affected_objects_bushido_and_refuses_source_binding() {
        let catalog =
            crate::rules_text::static_selected_render::base_power_toughness_tests::catalog();
        let operation = |subject_count| crate::StaticOperation::ModifyPowerToughnessByCount {
            count: CharacteristicCount::OwnBushidoValue,
            subject_count,
            power: 1,
            toughness: 1,
        };
        assert_eq!(
            render(&catalog, operation(true), None).unwrap(),
            vec![RulesTextToken::Text(
                "+1/+1 for each point of bushido it has".to_owned()
            )]
        );
        assert!(render(&catalog, operation(false), None).is_err());
    }
}
