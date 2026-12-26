//! A permanent keeps its identity as its characteristics change. Type
//! and subtype replacements share one operand group (rule 205.1a).
use super::super::{
    emit::Emitter,
    subtype_change::{self, Edit},
};
use super::{Affected, Change, ColorChange, NodeStatic, selected_contribution};
use crate::gather::Gather as _;
use crate::{CardTypeChangeMode as Mode, PermanentType};
use vizier_rules::{ContributionKind as Kind, Operation, ProgramKind, ValueType};

#[derive(Clone, Copy)]
pub(super) enum Replacement {
    CardTypes(u8),
    AddCardType(PermanentType),
    Artifact(&'static str),
    Name(vizier_core::Hash256),
    Abilities,
    Base(i64, i64),
    BasePower(i64),
    BaseToughness(i64),
}

/// Each field supplies one independent layer. The layer order comes
/// from rule 613, regardless of the order in the Oracle sentence.
#[derive(Default)]
struct Layers {
    kind: Option<u8>,
    keywords: Vec<crate::GrantedKeyword>,
    subtype: Option<(PermanentType, &'static str, Mode)>,
    name: Option<vizier_core::Hash256>,
    colors: Option<ColorChange>,
    remove: bool,
    /// Every land type goes, and the card types stay (rule 205.1a).
    clear_lands: bool,
    base: Option<(i64, i64)>,
    pump: Option<(i64, i64)>,
    removed_keyword: Option<crate::GrantedKeyword>,
}

impl Layers {
    fn read(changes: &[Change]) -> Option<Self> {
        let mut layers = Self::default();
        for change in changes {
            let unique = match change {
                Change::Replace(Replacement::CardTypes(ty)) => layers.kind.replace(*ty).is_none(),
                Change::Replace(Replacement::Base(p, t)) => layers.base.replace((*p, *t)).is_none(),
                Change::Replace(Replacement::Abilities) => {
                    layers.keywords.is_empty() && !std::mem::replace(&mut layers.remove, true)
                }
                Change::Replace(Replacement::Name(name)) => layers.name.replace(*name).is_none(),
                Change::Keyword(keyword) if layers.removed_keyword.is_none() => {
                    let added = !layers.keywords.contains(keyword);
                    layers.keywords.push(*keyword);
                    added
                }
                Change::RemoveKeyword(keyword) if layers.keywords.is_empty() => {
                    layers.removed_keyword.replace(*keyword).is_none()
                }
                Change::Pump(p, t) => layers.pump.replace((*p, *t)).is_none(),
                Change::Colors(mask) => layers.colors.replace(*mask).is_none(),
                Change::Replace(Replacement::Artifact(name)) => layers
                    .subtype
                    .replace((PermanentType::Artifact, name, Mode::Replace))
                    .is_none(),
                Change::Subtypes(Edit::Creature {
                    mode:
                        mode @ (Mode::RetainCardTypesReplaceCreatureSubtypes | Mode::RetainExisting),
                    names,
                }) => {
                    let [name] = names.as_slice() else {
                        return None;
                    };
                    layers
                        .subtype
                        .replace((PermanentType::Creature, name, *mode))
                        .is_none()
                }
                Change::Subtypes(Edit::Land(types)) => {
                    let [land] = types.as_slice() else {
                        return None;
                    };
                    layers
                        .subtype
                        .replace((PermanentType::Land, land.oracle_name(), Mode::Replace))
                        .is_none()
                }
                Change::Subtypes(Edit::ReplaceOf(PermanentType::Land, names))
                    if names.is_empty() =>
                {
                    !std::mem::replace(&mut layers.clear_lands, true)
                }
                Change::Replace(
                    Replacement::AddCardType(_)
                    | Replacement::BasePower(_)
                    | Replacement::BaseToughness(_),
                )
                | Change::Subtypes(
                    Edit::Creature { .. }
                    | Edit::Added(_)
                    | Edit::Removed(_)
                    | Edit::ClearCreatureTypes
                    | Edit::ReplaceOf(..),
                )
                | Change::EntryColor
                | Change::SecondLandType
                | Change::EntryLandType
                | Change::Rule(_)
                | Change::BlockedBy(_)
                | Change::CountPump(_)
                | Change::CountBase(_)
                | Change::ManaValueBase
                | Change::CounterBase(_)
                | Change::Gain(_)
                | Change::Control(_)
                | Change::Keyword(_)
                | Change::RemoveKeyword(_)
                | Change::Grant(_)
                | Change::ExemptProtection(_)
                | Change::ProtectionMulticolored
                | Change::Characteristic(_) => return None,
            };
            if !unique {
                return None;
            }
        }
        Some(layers)
    }

    fn program(&self) -> Option<vizier_rules::Program> {
        let mut emitter = Emitter::default();
        if self.remove {
            let lingering = emitter.register(ValueType::Bool);
            emitter.push(Operation::ConstBool {
                out: lingering,
                value: false,
            });
            emitter.push(Operation::EmitContribution {
                kind: Kind::RemoveAllAbilities,
                inputs: vec![lingering],
            });
        }
        if let Some(kind) = self.kind {
            if self
                .subtype
                .is_some_and(|(_, _, mode)| mode == Mode::RetainExisting)
            {
                return None;
            }
            if self
                .subtype
                .is_some_and(|(domain, _, _)| domain.runtime_bit() & kind == 0)
            {
                return None;
            }
            let operands = subtype_change::operands(
                kind,
                Mode::Replace,
                self.subtype.map(|(_, name, _)| name),
            )?;
            contribution(&mut emitter, Kind::ChangeCardTypes, operands);
        } else if let Some((domain, name, mode)) = self.subtype {
            // A replacement of the enchanted creature's subtype keeps
            // Creature and all its other card types (rule 205.1a).
            if domain != PermanentType::Creature {
                return None;
            }
            let operands = subtype_change::operands(
                if mode == Mode::RetainExisting {
                    0
                } else {
                    domain.runtime_bit()
                },
                mode,
                Some(name),
            )?;
            contribution(&mut emitter, Kind::ChangeCardTypes, operands);
        }
        if self.clear_lands {
            if self.kind.is_some() || self.subtype.is_some() {
                return None;
            }
            let operands = subtype_change::operands(
                PermanentType::Land.runtime_bit(),
                Mode::ClearSubtypesOfCardType,
                None,
            )?;
            contribution(&mut emitter, Kind::ChangeCardTypes, operands);
        }
        if let Some(color) = self.colors {
            let (kind, mask) = color.contribution();
            contribution(&mut emitter, kind, [i64::from(mask)]);
        }
        if let Some((power, toughness)) = self.base {
            contribution(
                &mut emitter,
                Kind::SetBasePowerToughness,
                [power, toughness],
            );
        }
        if let Some((power, toughness)) = self.pump {
            contribution(&mut emitter, Kind::ModifyPowerToughness, [power, toughness]);
        }
        if let Some(keyword) = self.removed_keyword {
            contribution(&mut emitter, Kind::RemoveKeyword, [keyword.runtime_tag()]);
        }
        for keyword in &self.keywords {
            contribution(&mut emitter, Kind::GrantKeyword, [keyword.runtime_tag()]);
        }
        if let Some(name) = self.name {
            let words = name.0.as_chunks::<8>().0;
            contribution::<4>(
                &mut emitter,
                Kind::SetCardName,
                std::array::from_fn(|i| i64::from_le_bytes(words[i])),
            );
        }
        Some(emitter.finish(ProgramKind::ContinuousContribution))
    }
}

fn contribution<const N: usize>(emitter: &mut Emitter, kind: Kind, values: [i64; N]) {
    let inputs = values
        .into_iter()
        .map(|value| emitter.constant(value))
        .gather();
    emitter.push(Operation::EmitContribution { kind, inputs });
}

pub(super) fn combine(affected: Affected, changes: &[Change]) -> Option<NodeStatic> {
    if changes
        .iter()
        .any(|change| matches!(change, Change::Replace(Replacement::AddCardType(_))))
    {
        return super::animation::combine(affected, changes);
    }
    // The source alone is chosen by identity, so no change of its types
    // moves it out of its own selection.
    let source = matches!(affected, Affected::Source);
    let mut selector = match affected {
        Affected::Selector(selector) => selector,
        Affected::Source => Box::new(super::source_selector(vec![PermanentType::Creature])),
        Affected::SourceSpell
        | Affected::PreviousAttack
        | Affected::FirstLandType
        | Affected::CreaturePowerBelowSource
        | Affected::LandwalkCreatures
        | Affected::CastSpell(_) => return None,
    };
    let layers = Layers::read(changes)?;
    // A described group and the source itself take only the changes that no
    // type or color selector reads (rule 613.8).
    if !selector.attached_to_source()
        && !source
        && (layers.kind.is_some()
            || layers.subtype.is_some()
            || layers.colors.is_some()
            || layers.name.is_some())
    {
        return None;
    }
    if layers.kind.is_none()
        && layers.subtype.is_some()
        && selector.permanent_types != [PermanentType::Creature]
    {
        return None;
    }
    if layers.base.is_some()
        && layers
            .kind
            .is_some_and(|mask| mask & PermanentType::Creature.runtime_bit() == 0)
    {
        return None;
    }
    let selects_type = layers.kind.is_some()
        || layers.subtype.is_some()
        || layers.colors.is_some()
        || layers.name.is_some();
    if source && selects_type
        || layers.kind == Some(PermanentType::Land.runtime_bit())
            && selector.permanent_types == PermanentType::ALL
    {
        selector.permanent_types.clear();
    }
    Some(selected_contribution(
        *selector,
        layers.program()?,
        layers.keywords,
        false,
    ))
}

#[cfg(test)]
#[test]
fn replacing_a_type_cannot_consume_a_conflicting_subtype_or_two_bases() {
    let changes = [
        Change::Replace(Replacement::CardTypes(PermanentType::Land.runtime_bit())),
        Change::Replace(Replacement::Artifact("Clue")),
    ];
    assert!(Layers::read(&changes).unwrap().program().is_none());
    let base = Change::Replace(Replacement::Base(1, 1));
    assert!(Layers::read(&[base.clone(), base]).is_none());
}

#[cfg(test)]
mod tests {
    use super::super::super::{CompilePath, tests::probe_source};
    use super::*;
    use vizier_rules::Operation;

    #[test]
    fn static_replacement_normal_programs_and_metadata() {
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for (text, expected, grant) in [
            (
                "Enchant creature\nEnchanted creature is a Treefolk with base power and toughness 0/4 and loses all abilities.",
                vec![
                    Kind::RemoveAllAbilities,
                    Kind::ChangeCardTypes,
                    Kind::SetBasePowerToughness,
                ],
                None,
            ),
            (
                "Enchant creature\nEnchanted creature loses all abilities and is a blue Fish with base power and toughness 0/1.",
                vec![
                    Kind::RemoveAllAbilities,
                    Kind::ChangeCardTypes,
                    Kind::SetColorSet,
                    Kind::SetBasePowerToughness,
                ],
                None,
            ),
            (
                "Enchant creature\nEnchanted creature has base power and toughness 9/10 and has indestructible.",
                vec![Kind::SetBasePowerToughness, Kind::GrantKeyword],
                Some(crate::GrantedKeyword::Indestructible),
            ),
            (
                "Enchant creature\nEnchanted creature is a Citizen with base power and toughness 1/1. It has defender and loses all other abilities. (It also loses all other creature types.)",
                vec![
                    Kind::RemoveAllAbilities,
                    Kind::ChangeCardTypes,
                    Kind::SetBasePowerToughness,
                    Kind::GrantKeyword,
                ],
                Some(crate::GrantedKeyword::Defender),
            ),
        ] {
            let mut source = probe_source("Enchantment — Aura", text);
            source.keywords = vec!["Enchant".into()];
            let (path, result) = grammar.compile_with_path(&source, &rules);
            assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
            let compiled = result.unwrap();
            let ability = compiled
                .abilities
                .iter()
                .find(|a| a.static_selector.is_some())
                .unwrap();
            let kinds: Vec<_> = ability
                .program
                .operations
                .iter()
                .filter_map(|op| {
                    if let Operation::EmitContribution { kind, .. } = op {
                        Some(*kind)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(kinds, expected, "{text}");
            assert_eq!(ability.keywords, grant.into_iter().gather::<Vec<_>>());
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
            let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        }
    }

    #[test]
    fn static_replacement_refuses_conflicting_and_reordered_changes() {
        let grant = Change::Keyword(crate::GrantedKeyword::Defender);
        let remove = Change::Replace(Replacement::Abilities);
        assert!(Layers::read(&[grant, remove]).is_none());
        assert!(Layers::read(&[Change::Pump(1, 1), Change::Pump(2, 2)]).is_none());
        let changes = [Change::Pump(-2, 0), Change::Replace(Replacement::Abilities)];
        let layers = Layers::read(&changes).unwrap();
        assert!(layers.program().is_some());
        let selector = super::super::selector(
            vec![PermanentType::Creature],
            super::super::Atoms {
                relation: Some(crate::StaticObjectRelation::AttachedToSource),
                ..Default::default()
            },
        );
        let selected = combine(Affected::Selector(Box::new(selector)), &changes).unwrap();
        let program = &selected.program;
        assert!(matches!(
            vizier_content_magic::decode_static_operations(program)
                .unwrap()
                .as_slice(),
            [
                vizier_content_magic::StaticOperation::RemoveAllAbilities { .. },
                vizier_content_magic::StaticOperation::ModifyPowerToughness {
                    power: -2,
                    toughness: 0,
                    keyword: None
                },
            ]
        ));
    }
}
