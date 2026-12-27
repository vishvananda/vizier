//! Literal subtype edits shared by static and resolving effects (rules
//! 205.1 and 305.7). The first replacement clears the specified domain.
//! Every subsequent name must preserve the earlier ones. Each listed subtype
//! makes one contribution for each affected permanent.

use super::context::{Lowered, Lowering, NodeCapability};
use super::emit::Emitter;
use super::vocabulary;
use crate::gather::Gather as _;
use crate::{BasicLandType, CardTypeChangeMode, PermanentType, StaticPermanentEffect};
use oracle_ir_grammar::model::{ir, mtg_types};
use vizier_rules::{ContributionKind, Operation};

#[derive(Clone)]
pub(super) enum Edit {
    /// Set basic land types (rule 305.7).
    Land(Vec<BasicLandType>),
    /// Add creature types, or replace the creature types the object has.
    Creature {
        mode: CardTypeChangeMode,
        names: Vec<&'static str>,
    },
    /// Add subtypes of which at least one is an artifact or land type.
    Added(Vec<&'static str>),
    /// Remove the named subtypes.
    Removed(Vec<&'static str>),
    /// Remove every creature type.
    ClearCreatureTypes,
    /// Remove every subtype of one noncreature card type, then add the
    /// named subtypes of that type.
    ReplaceOf(PermanentType, Vec<&'static str>),
}

/// The card type an object needs to have the subtype (rule 205.3d).
pub(super) fn card_type_of(name: &str) -> PermanentType {
    vizier_content_magic::noncreature_subtype_card_type(name).unwrap_or(PermanentType::Creature)
}

/// The creature, artifact and land types of a literal list. Other subtypes
/// change more than the type line, so they refuse.
fn names(types: &[mtg_types::SubType]) -> Option<Vec<&'static str>> {
    let names = types
        .iter()
        .map(|ty| {
            vocabulary::permanent_subtype_name(ty).filter(|name| {
                vizier_content_magic::is_creature_subtype(name)
                    || vizier_content_magic::noncreature_subtype_card_type(name).is_some()
            })
        })
        .collect::<Option<Vec<_>>>()?;
    (!names.is_empty()).then_some(names)
}

fn literal(edit: &ir::SubtypeEdit) -> Option<Edit> {
    use ir::{SubtypeEdit as E, SubtypeReplacement as R};
    use mtg_types::SubtypeDomain as Domain;
    match edit {
        E::Replace(R::Land(types)) => {
            let mut seen = 0;
            let mut lands = Vec::new();
            for ty in types {
                let land = vocabulary::land_type(ty)?;
                if seen & land.runtime_bit() != 0 {
                    return None;
                }
                seen |= land.runtime_bit();
                lands.push(land);
            }
            (!lands.is_empty()).then_some(Edit::Land(lands))
        }
        // A permanent can become an Aura (rule 303.4). No engine part
        // takes the subtype away or mixes it with others.
        E::Add(types) if matches!(types.as_slice(), [mtg_types::SubType::Aura]) => {
            Some(Edit::Added(vec!["Aura"]))
        }
        E::Add(types) => {
            let names = names(types)?;
            Some(
                if names
                    .iter()
                    .all(|name| vizier_content_magic::is_creature_subtype(name))
                {
                    Edit::Creature {
                        mode: CardTypeChangeMode::RetainExisting,
                        names,
                    }
                } else {
                    Edit::Added(names)
                },
            )
        }
        // A replacement with no creature type removes them all.
        E::Replace(R::Creature(types)) if types.is_empty() => Some(Edit::ClearCreatureTypes),
        E::Replace(R::Creature(types)) => Some(Edit::Creature {
            mode: CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
            names: types
                .iter()
                .map(|ty| {
                    vocabulary::registered_creature_type(serde_json::to_value(ty).ok()?.as_str()?)
                })
                .collect::<Option<Vec<_>>>()?,
        }),
        E::Remove(types) => names(types).map(Edit::Removed),
        E::Clear(Domain::Creature) => Some(Edit::ClearCreatureTypes),
        E::Clear(Domain::Land) => Some(Edit::ReplaceOf(PermanentType::Land, Vec::new())),
        E::Clear(Domain::Artifact) => Some(Edit::ReplaceOf(PermanentType::Artifact, Vec::new())),
        E::Replace(R::Artifact(types)) => {
            let names = types
                .iter()
                .map(|ty| {
                    let name = serde_json::to_value(ty).ok()?;
                    let name = vizier_content_magic::characteristic_subtype_tag(name.as_str()?)
                        .and_then(vizier_content_magic::characteristic_subtype_name)?;
                    (card_type_of(name) == PermanentType::Artifact).then_some(name)
                })
                .collect::<Option<Vec<_>>>()?;
            Some(Edit::ReplaceOf(PermanentType::Artifact, names))
        }
        E::Clear(
            Domain::Battle
            | Domain::Dungeon
            | Domain::Enchantment
            | Domain::Plane
            | Domain::Planeswalker
            | Domain::Spell,
        )
        | E::Replace(R::Enchantment(_)) => None,
    }
}

/// "It's a Treasure artifact" sets the card type with no "in addition", so
/// the named artifact types replace the ones the object had (rule 205.1a).
pub(super) fn beside(edit: Edit, changes: &[ir::Change]) -> Edit {
    let sets_artifact = changes.iter().any(|change| {
        matches!(change, ir::Change::SetCardTypes(kinds) if kinds.iter().any(|kind| {
            vocabulary::permanent_type(kind) == Some(PermanentType::Artifact)
        }))
    });
    if sets_artifact
        && let Edit::Added(names) = &edit
        && names
            .iter()
            .all(|name| card_type_of(name) == PermanentType::Artifact)
    {
        return Edit::ReplaceOf(PermanentType::Artifact, names.clone());
    }
    edit
}

pub(super) fn lower(lowering: &mut Lowering, edit: &ir::SubtypeEdit) -> Lowered<Edit> {
    literal(edit).ok_or_else(|| lowering.refuse("SubtypeEdit", edit, gap(edit)))
}

/// What a list with no reading lacks.
fn gap(edit: &ir::SubtypeEdit) -> NodeCapability {
    use ir::SubtypeEdit as E;
    match edit {
        E::Clear(_) | E::Replace(_) => NodeCapability::Engine(
            "removal of every subtype of a card type that keeps the card type",
        ),
        E::Add(_) | E::Remove(_) => {
            NodeCapability::Engine("subtype that the characteristics cannot hold")
        }
    }
}

/// The three literal inputs of `ChangeCardTypes` in both kinds of program.
pub(super) fn operands(mask: u8, mode: CardTypeChangeMode, name: Option<&str>) -> Option<[i64; 3]> {
    let tag = name.map_or(Some(-1), vizier_content_magic::characteristic_subtype_tag)?;
    Some([i64::from(mask), mode.runtime_tag(), tag])
}

/// The inputs of the contributions of one resolving effect, in order: the
/// card types it adds (`mask`) and its subtype edit. A basic land type
/// replacement has its own contribution, so it returns `None`.
pub(super) fn contributions(edit: Option<&Edit>, mask: u8) -> Option<Vec<[i64; 3]>> {
    use CardTypeChangeMode as Mode;
    // The first contribution carries the card types and the replacement.
    let each = |mode, names: &[&str]| {
        names
            .iter()
            .enumerate()
            .map(|(index, name)| {
                if index == 0 {
                    operands(mask, mode, Some(name))
                } else {
                    operands(0, Mode::RetainExisting, Some(name))
                }
            })
            .collect::<Option<Vec<_>>>()
    };
    let types = || operands(mask, Mode::RetainExisting, None);
    match edit {
        None => Some(vec![types()?]),
        Some(Edit::Creature { mode, names }) => each(*mode, names),
        Some(Edit::Added(names)) => each(Mode::RetainExisting, names),
        Some(Edit::Removed(names)) => {
            let mut all = Vec::new();
            if mask != 0 {
                all.push(types()?);
            }
            for name in names {
                all.push(operands(0, Mode::RemoveSubtype, Some(name))?);
            }
            Some(all)
        }
        Some(Edit::ClearCreatureTypes) => {
            let mut all = vec![operands(0, Mode::ClearCreatureSubtypes, None)?];
            if mask != 0 {
                all.push(types()?);
            }
            Some(all)
        }
        Some(Edit::ReplaceOf(kind, names)) => {
            let cleared = kind.runtime_bit();
            let mut all = vec![operands(cleared, Mode::ClearSubtypesOfCardType, None)?];
            if mask != 0 {
                all.push(types()?);
            }
            for name in names {
                all.push(operands(0, Mode::RetainExisting, Some(name))?);
            }
            Some(all)
        }
        Some(Edit::Land(_)) => None,
    }
}

impl Edit {
    /// The static contributions for one attached host. Each added subtype
    /// must belong to the host's card type.
    pub(super) fn append(
        &self,
        host: PermanentType,
        emitter: &mut Emitter,
        effects: &mut Vec<StaticPermanentEffect>,
    ) -> Option<()> {
        let mut emit =
            |name: &'static str, type_change: CardTypeChangeMode, kind: Option<PermanentType>| {
                let mask = kind.map_or(0, PermanentType::runtime_bit);
                let inputs = operands(mask, type_change, Some(name))?
                    .into_iter()
                    .map(|value| emitter.constant(value))
                    .gather();
                emitter.push(Operation::EmitContribution {
                    kind: ContributionKind::ChangeCardTypes,
                    inputs,
                });
                effects.push(StaticPermanentEffect::ChangeCardTypes {
                    card_types: kind.into_iter().gather(),
                    subtype: Some(name.to_owned()),
                    type_change,
                });
                Some(())
            };
        match self {
            Self::Land(types) if host == PermanentType::Land => {
                let mut mode = CardTypeChangeMode::ReplaceLandSubtypes;
                for ty in types {
                    emit(ty.oracle_name(), mode, Some(host))?;
                    mode = CardTypeChangeMode::RetainExisting;
                }
            }
            Self::Creature { mode, names } if host == PermanentType::Creature => {
                let mut mode = *mode;
                for name in names {
                    emit(name, mode, None)?;
                    mode = CardTypeChangeMode::RetainExisting;
                }
            }
            Self::Added(names) if names.iter().all(|name| card_type_of(name) == host) => {
                for name in names {
                    emit(name, CardTypeChangeMode::RetainExisting, None)?;
                }
            }
            Self::Land(_)
            | Self::Creature { .. }
            | Self::Added(_)
            | Self::Removed(_)
            | Self::ClearCreatureTypes
            | Self::ReplaceOf(..) => return None,
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CompilePath, tests::probe_source};
    use super::*;

    #[test]
    fn attached_edits_preserve_each_earlier_name_and_the_affected_host() {
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for (text, names) in [
            ("Enchant land\nEnchanted land is an Island.", vec!["Island"]),
            (
                "Enchant land\nEnchanted land is a Mountain, Forest, and Plains.",
                vec!["Mountain", "Forest", "Plains"],
            ),
            (
                "Enchant creature\nEnchanted creature gets +3/+3, has reach, and is a Giant in addition to its other types.",
                vec!["Giant"],
            ),
        ] {
            let mut source = probe_source("Enchantment — Aura", text);
            source.keywords = vec!["Enchant".to_owned()];
            let (path, result) = grammar.compile_with_path(&source, &rules);
            assert_eq!(path, CompilePath::Node, "{text}");
            let compiled = result.unwrap();
            let node = &compiled.abilities[1];
            // A single printed basic land type uses the scalar contribution.
            if names == ["Island"] {
                assert!(node.program.operations.windows(2).any(|ops|matches!(ops,[
                    vizier_rules::Operation::ConstInt { out, value },
                    vizier_rules::Operation::EmitContribution {kind:vizier_rules::ContributionKind::SetBasicLandType, inputs},
                ] if *value == i64::from(crate::BasicLandType::Island.runtime_bit()) && inputs == &[*out])));
                continue;
            }
            let decoded = vizier_content_magic::decode_static_operations(&node.program).unwrap();
            let actual: Vec<_> = decoded
                .iter()
                .filter_map(|operation| {
                    if let vizier_content_magic::StaticOperation::ChangeSelectedCardTypes {
                        subtype: Some(name),
                        ..
                    } = operation
                    {
                        Some(*name)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(actual, names, "{text}");
        }
    }

    #[test]
    fn a_replacement_requires_a_nonempty_set_of_distinct_basic_land_types() {
        use oracle_ir_grammar::model::mtg_types::LandType;
        for types in [vec![], vec![LandType::Forest, LandType::Forest]] {
            let edit = ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Land(types));
            assert!(lower(&mut Lowering::default(), &edit).is_err());
        }
    }
}
