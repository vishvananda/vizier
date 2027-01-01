//! Copiable token exceptions retain names, abilities, supertypes and card types.
use crate::state::CopiableValues;
use std::collections::BTreeSet;
use vizier_content_magic::token_copy_program::CopyChange;
use vizier_content_magic::{
    AbilityDefId, AbilityKind, AbilityTrait, AbilityZone, DefinedChoice, DefinitionCatalog,
    NumberExpr, PermanentType, StaticOperation, TokenDefinition, TypeList,
};

use super::EngineFault;

pub(super) fn apply(values: &mut CopiableValues, token: &TokenDefinition) {
    values.colors = token.colors;
    values.mana_cost = None;
    for subtype in &token.type_line.subtypes {
        if !values.type_line.subtypes.contains(subtype) {
            values.type_line.subtypes.push(*subtype);
        }
    }
    values.type_line.subtypes.sort();
}

/// Apply the listed exceptions to the copied values (707.9a, 707.9b). One pass
/// over the changes. A value that an exception sets also removes the copied
/// ability that defines it (707.9d).
pub(in crate::game) fn apply_changes(
    values: &mut CopiableValues,
    token: &TokenDefinition,
    catalog: &DefinitionCatalog,
    rules: &crate::state::CharacteristicRules,
) -> Result<(), EngineFault> {
    apply_creation_changes(values, None, token, catalog, rules)
}

/// A creation can supply a signed size. The definition must request both
/// operands, and the numbers become copiable before any entry rule runs.
pub(super) fn apply_creation_changes(
    values: &mut CopiableValues,
    size: Option<(i64, i64)>,
    token: &TokenDefinition,
    catalog: &DefinitionCatalog,
    rules: &crate::state::CharacteristicRules,
) -> Result<(), EngineFault> {
    if size.is_some() && !token.copy_changes.contains(&CopyChange::SetPowerToughness) {
        return Err(EngineFault::AbilityDefinition);
    }
    let line = &token.type_line;
    for change in &token.copy_changes {
        match change {
            CopyChange::RemoveSupertypes => values
                .type_line
                .supertypes
                .retain(|kind| !line.supertypes.contains(kind)),
            CopyChange::AddSupertypes => {
                union(&mut values.type_line.supertypes, &line.supertypes);
            }
            CopyChange::SetCardTypes => {
                let before = values.type_line.subtypes.clone();
                crate::state::characteristics::set_card_types(
                    catalog,
                    &mut values.type_line,
                    &line.card_types,
                );
                crate::state::characteristics::drop_lost_land_mana(
                    catalog,
                    rules,
                    &before,
                    &values.type_line.subtypes,
                    &mut values.abilities,
                );
                let creature = ["Creature", "Kindred"].iter().any(|name| {
                    catalog
                        .registries
                        .card_types
                        .id_for(name)
                        .is_some_and(|kind| values.type_line.card_types.contains(&kind))
                });
                if !creature {
                    drop_keyword(values, catalog, "Changeling");
                }
            }
            CopyChange::AddCardTypes => {
                union(&mut values.type_line.card_types, &line.card_types);
            }
            // Setting creature types keeps the other subtypes and every
            // card type (205.1a).
            CopyChange::SetCreatureTypes => {
                drop_keyword(values, catalog, "Changeling");
                values.abilities.retain(|id| {
                    !vizier_content_magic::defined_characteristics(catalog, &[*id]).any(
                        |(_, choice, subtypes)| {
                            matches!(
                                choice,
                                Some(
                                    DefinedChoice::CreatureType | DefinedChoice::EveryCreatureType
                                )
                            ) || subtypes.iter().any(Option::is_some)
                        },
                    )
                });
                let creature_types = vizier_content_magic::CREATURE_SUBTYPES
                    .lines()
                    .filter_map(|name| catalog.registries.subtypes.id_for(name))
                    .collect::<BTreeSet<_>>();
                values
                    .type_line
                    .subtypes
                    .retain(|kind| !creature_types.contains(kind));
                union(&mut values.type_line.subtypes, &line.subtypes);
            }
            // The copy gains a subtype only if it has its card type
            // (205.3d).
            CopyChange::AddCreatureTypes => {
                let mut added = line.clone();
                crate::state::characteristics::retain_subtypes_of(
                    catalog,
                    &mut added,
                    &values.type_line.card_types,
                );
                union(&mut values.type_line.subtypes, &added.subtypes);
            }
            // The other subtypes and every card type stay (205.1a). Only
            // an artifact can have an artifact type (205.3d).
            CopyChange::SetArtifactTypes => {
                values.type_line.subtypes.retain(|kind| {
                    catalog.registries.subtypes.get(*kind).is_some_and(|entry| {
                        vizier_content_magic::noncreature_subtype_card_type(
                            entry.external_id.as_str(),
                        ) != Some(PermanentType::Artifact)
                    })
                });
                if catalog
                    .registries
                    .card_types
                    .id_for("Artifact")
                    .is_some_and(|kind| values.type_line.card_types.contains(&kind))
                {
                    union(&mut values.type_line.subtypes, &line.subtypes);
                }
            }
            CopyChange::SetColors => {
                values.colors = token.colors;
                drop_keyword(values, catalog, "Devoid");
                values.abilities.retain(|id| {
                    let states_only_types = vizier_content_magic::defined_characteristics(
                        catalog,
                        &[*id],
                    )
                    .any(|(colors, choice, _)| colors == 0 && choice != Some(DefinedChoice::Color));
                    defines_power_toughness(catalog, *id)
                        || states_only_types
                        || !catalog.ability(*id).is_some_and(|ability| {
                            ability
                                .traits
                                .contains(&AbilityTrait::CharacteristicDefining)
                        })
                });
            }
            CopyChange::AddColors => {
                values.colors = vizier_content_magic::ColorSet::from_bits(
                    values.colors.bits() | token.colors.bits(),
                )
                .map_err(|_| EngineFault::Characteristics)?;
            }
            CopyChange::SetPowerToughness => {
                use vizier_content_magic::NumberVariable::ChosenX;
                let fields = (token.power.as_ref(), token.toughness.as_ref());
                let (power, toughness) = match size {
                    None => {
                        let (Some(NumberExpr::Constant(p)), Some(NumberExpr::Constant(t))) = fields
                        else {
                            return Err(EngineFault::AbilityDefinition);
                        };
                        (*p, *t)
                    }
                    Some(stats) => {
                        let (
                            Some(NumberExpr::Variable(ChosenX)),
                            Some(NumberExpr::Variable(ChosenX)),
                        ) = fields
                        else {
                            return Err(EngineFault::AbilityDefinition);
                        };
                        stats
                    }
                };
                values.power = Some(power.into());
                values.toughness = Some(toughness.into());
                values
                    .abilities
                    .retain(|id| !defines_power_toughness(catalog, *id));
            }
            CopyChange::AddAbilities => {
                for keyword in &token.keywords {
                    if !values.keywords.contains(keyword) {
                        values.keywords.push(*keyword);
                    }
                }
                values.keywords.sort_unstable();
                values.abilities.extend(token.abilities.iter().copied());
                values.abilities.sort_by_key(|id| id.index());
            }
            CopyChange::SetName => values.name = token.name,
        }
    }
    Ok(())
}

fn union<T: Copy + Ord>(into: &mut TypeList<T>, added: &TypeList<T>) {
    for value in added {
        if !into.contains(value) {
            into.push(*value);
        }
    }
    into.sort_unstable();
}

fn drop_keyword(values: &mut CopiableValues, catalog: &DefinitionCatalog, name: &str) {
    if let Some(keyword) = catalog.registries.keywords.id_for(name) {
        values.keywords.retain(|value| *value != keyword);
    }
}

fn defines_power_toughness(catalog: &DefinitionCatalog, id: AbilityDefId) -> bool {
    catalog.ability(id).is_some_and(|ability| {
        ability.kind == AbilityKind::Static
            && ability.active_zones.zones.contains(&AbilityZone::Any)
            && ability
                .programs
                .continuous
                .iter()
                .copied()
                .chain(ability.static_contributions.iter().map(|one| one.program))
                .any(|program| {
                    matches!(
                        catalog.static_operations(program),
                        Ok([StaticOperation::DefinePowerToughness { .. }
                            | StaticOperation::DefinePowerToughnessByValue { .. }])
                    )
                })
    })
}
