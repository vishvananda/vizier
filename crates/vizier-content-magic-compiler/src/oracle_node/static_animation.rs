//! Additive static characteristic contributions. Each effect retains the
//! object's other types and is evaluated over the live affected selector.
//! A creature subtype replacement keeps every other type (rule 205.1a).
use super::super::subtype_change::{self, Edit};
use super::{
    Affected, Atoms, Change, ColorChange, Lowered, Lowering, NodeCapability, NodeStatic,
    Replacement, TYPE, ir, selector, source_selector,
};
use crate::gather::Gather as _;
use crate::{
    CardTypeChangeMode, ManaColor, PermanentType, StaticObjectRelation,
    StaticPermanentEffect as Effect, StaticPermanentSelector,
};

/// Subtype changes of objects that are not one attachment are layer 4
/// contributions over the live selector (rule 613.1d). `None` leaves the
/// changes to the other owners.
pub(super) fn subtype_changes(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    affected: &Affected,
    changes: &[Change],
) -> Option<Lowered<NodeStatic>> {
    let edits_subtypes = changes.iter().any(|change| {
        matches!(
            change,
            Change::Subtypes(
                Edit::Creature { .. }
                    | Edit::Added(_)
                    | Edit::Removed(_)
                    | Edit::ClearCreatureTypes
                    | Edit::ReplaceOf(..)
            )
        )
    });
    // A recipient that also loses its abilities is one replacement.
    let replaced = changes
        .iter()
        .any(|change| matches!(change, Change::Replace(Replacement::Abilities)))
        && changes.iter().any(|change| {
            matches!(change, Change::Subtypes(Edit::ReplaceOf(PermanentType::Land, names))
                if names.is_empty())
        });
    if !edits_subtypes
        || replaced
        || matches!(affected, Affected::Selector(selector) if selector.attached_to_source())
    {
        return None;
    }
    let affected = if matches!(affected, Affected::Source) && lowering.source_creature {
        Affected::Selector(Box::new(source_selector(vec![PermanentType::Creature])))
    } else {
        affected.clone()
    };
    // Keep the type and base changes in one program so the layer-4
    // recipient can be continued into layer 7b by the runtime.
    if let Affected::Selector(selector) = &affected
        && {
            let mut bare = selector.as_ref().clone();
            bare.predicate = None;
            bare == super::selector(
                vec![PermanentType::Creature],
                Atoms {
                    controller: Some(super::StaticControllerScope::EnchantedPlayer),
                    relation: Some(StaticObjectRelation::Any),
                    ..Atoms::default()
                },
            )
        }
        && selector.predicate.as_deref().is_some_and(|definition| {
            definition.inputs.is_empty()
                && matches!(&definition.predicate, vizier_rules::ObjectPredicate::Not(inner)
                    if matches!(inner.as_ref(), vizier_rules::ObjectPredicate::Supertype(_)))
        })
        && let [first, second] = changes
    {
        let pair = match (first, second) {
            (
                Change::Replace(Replacement::Base(power, toughness)),
                Change::Subtypes(Edit::ClearCreatureTypes),
            )
            | (
                Change::Subtypes(Edit::ClearCreatureTypes),
                Change::Replace(Replacement::Base(power, toughness)),
            ) => Some((*power, *toughness)),
            _ => None,
        };
        if let Some((power, toughness)) = pair {
            let effects = [
                Effect::ChangeCardTypes {
                    card_types: Vec::new(),
                    subtype: None,
                    type_change: CardTypeChangeMode::ClearCreatureSubtypes,
                },
                Effect::SetBasePowerToughness { power, toughness },
            ];
            let program =
                crate::compiler_static_selected::static_selected_permanent_effects_program(
                    &effects,
                );
            return Some(Ok(super::selected_contribution(
                selector.as_ref().clone(),
                program,
                Vec::new(),
                false,
            )));
        }
    }
    Some(combine(affected, changes).ok_or_else(|| {
        lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("subtype change of this recipient"),
        )
    }))
}

/// Whether every object that the selector matches has this card type.
fn guarantees(selector: &StaticPermanentSelector, kind: PermanentType) -> bool {
    if !selector.permanent_types.is_empty() {
        return selector.permanent_types == [kind];
    }
    !selector.subtypes.is_empty()
        && selector.subtypes.iter().all(|name| {
            if kind == PermanentType::Creature {
                vizier_content_magic::is_creature_subtype(name)
            } else {
                vizier_content_magic::noncreature_subtype_card_type(name) == Some(kind)
            }
        })
}

pub(super) fn combine(affected: Affected, changes: &[Change]) -> Option<NodeStatic> {
    let selector = match affected {
        Affected::Selector(selector) => *selector,
        Affected::Source => selector(
            Vec::new(),
            Atoms {
                relation: Some(StaticObjectRelation::Source),
                ..Atoms::default()
            },
        ),
        Affected::SourceSpell
        | Affected::CastSpell(_)
        | Affected::PreviousAttack
        | Affected::FirstLandType
        | Affected::CreaturePowerBelowSource
        | Affected::LandwalkCreatures => return None,
    };
    let untyped = selector.permanent_types.is_empty()
        && selector.subtypes.is_empty()
        && matches!(
            selector.object_relation,
            StaticObjectRelation::Any | StaticObjectRelation::OtherThanSource
        );
    let mut types = Vec::new();
    let mut names = Vec::new();
    let mut replaces = false;
    let mut sets_type = false;
    let mut removes = false;
    let mut pump = None;
    let mut base = None;
    let mut mana_value_base = false;
    let mut colors = None;
    let mut keywords = Vec::new();
    for change in changes {
        match change {
            Change::Replace(Replacement::AddCardType(kind)) if !types.contains(kind) => {
                types.push(*kind);
            }
            // "He's a 7/7 Dragon God creature": the object has no other card
            // type, and no subtype of one (rule 205.1a).
            Change::Replace(Replacement::CardTypes(mask))
                if *mask == PermanentType::Creature.runtime_bit() && types.is_empty() =>
            {
                types.push(PermanentType::Creature);
                sets_type = true;
            }
            Change::Replace(Replacement::Base(power, toughness)) if base.is_none() => {
                base = Some((*power, *toughness));
            }
            // The removal is read before every ability that the same effect
            // grants.
            Change::Replace(Replacement::Abilities) if !removes && keywords.is_empty() => {
                removes = true;
            }
            Change::ManaValueBase if !mana_value_base => mana_value_base = true,
            Change::Colors(ColorChange::Set(mask)) if colors.is_none() => colors = Some(*mask),
            Change::Pump(power, toughness) if pump.is_none() => {
                pump = Some((*power, *toughness));
            }
            Change::Subtypes(
                Edit::Creature {
                    mode: CardTypeChangeMode::RetainExisting,
                    names: added,
                }
                | Edit::Added(added),
            ) => {
                for name in added {
                    if names.contains(name) {
                        return None;
                    }
                    names.push(*name);
                }
            }
            // A replacement must precede every addition.
            Change::Subtypes(Edit::Creature {
                mode: CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
                names: set,
            }) if names.is_empty() => {
                replaces = true;
                for name in set {
                    if names.contains(name) {
                        return None;
                    }
                    names.push(*name);
                }
            }
            Change::Keyword(keyword) if !keywords.contains(keyword) => keywords.push(*keyword),
            Change::Replace(_)
            | Change::Colors(_)
            | Change::Subtypes(_)
            | Change::Keyword(_)
            | Change::RemoveKeyword(_)
            | Change::Pump(..)
            | Change::CountPump(_)
            | Change::CountBase(_)
            | Change::ManaValueBase
            | Change::CounterBase(_)
            | Change::EntryLandType
            | Change::SecondLandType
            | Change::EntryColor
            | Change::Control(_)
            | Change::Gain(_)
            | Change::Rule(_)
            | Change::BlockedBy(_)
            | Change::Grant(_)
            | Change::ExemptProtection(_)
            | Change::ProtectionMulticolored
            | Change::Characteristic(_) => return None,
        }
    }
    if types.is_empty() && names.is_empty() {
        return None;
    }
    // A new card type keeps no creature subtype, so the text names them.
    if sets_type && (!replaces || types != [PermanentType::Creature]) {
        return None;
    }
    // Every permanent has a type line, so an added card type needs no type
    // predicate. Another change of an untyped selection is not admitted.
    if untyped
        && (!names.is_empty()
            || replaces
            || removes
            || colors.is_some()
            || pump.is_some()
            || base.is_some()
            || mana_value_base
            || !keywords.is_empty())
    {
        return None;
    }
    // The type change that makes them creatures chooses the objects whose
    // mana values set the base (rule 613.6), and one base value applies.
    if mana_value_base && (base.is_some() || !types.contains(&PermanentType::Creature)) {
        return None;
    }
    let has = |kind| types.contains(&kind) || guarantees(&selector, kind);
    // An object gains a subtype only with its card type (rule 205.3d), and
    // only a creature has power and toughness (rule 208.3).
    if !names
        .iter()
        .all(|name| has(subtype_change::card_type_of(name)))
        || ((pump.is_some() || (types.is_empty() && base.is_some()))
            && !has(PermanentType::Creature))
    {
        return None;
    }
    let mut effects = Vec::new();
    if removes {
        effects.push(Effect::RemoveAllAbilities);
    }
    let mut names = names.into_iter();
    effects.push(Effect::ChangeCardTypes {
        card_types: types,
        subtype: names.next().map(str::to_owned),
        type_change: if sets_type {
            CardTypeChangeMode::Replace
        } else if replaces {
            CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes
        } else {
            CardTypeChangeMode::RetainExisting
        },
    });
    for name in names {
        effects.push(Effect::ChangeCardTypes {
            card_types: Vec::new(),
            subtype: Some(name.to_owned()),
            type_change: CardTypeChangeMode::RetainExisting,
        });
    }
    if let Some(mask) = colors {
        effects.push(Effect::SetColors(
            ManaColor::ALL
                .into_iter()
                .filter(|color| color.runtime_bit() & mask != 0)
                .gather(),
        ));
    }
    if let Some((power, toughness)) = base {
        effects.push(Effect::SetBasePowerToughness { power, toughness });
    }
    if let Some((power, toughness)) = pump {
        effects.push(Effect::ModifyPowerToughness { power, toughness });
    }
    effects.extend(keywords.iter().copied().map(Effect::GrantKeyword));
    if effects.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return None;
    }
    let mut program =
        crate::compiler_static_selected::static_selected_permanent_effects_program(&effects);
    if mana_value_base {
        let end = program.operations.len().checked_sub(1)?;
        program.operations.insert(
            end,
            vizier_rules::Operation::EmitContribution {
                kind: vizier_rules::ContributionKind::SetBasePowerToughnessToManaValue,
                inputs: Vec::new(),
            },
        );
    }
    Some(super::selected_contribution(
        selector, program, keywords, false,
    ))
}

#[cfg(test)]
mod tests {
    use super::super::super::{CompilePath, context::Lowering, tests::probe_source};
    use super::*;
    use oracle_ir_grammar::model::{ir, mtg_types::CardType};
    use vizier_rules::{ContributionKind, Operation};

    fn lower(change: &ir::Change) -> Change {
        super::super::lower_change(&mut Lowering::default(), change).unwrap()
    }

    fn land_selector() -> Affected {
        Affected::Selector(Box::new(selector(
            vec![PermanentType::Land],
            Atoms::default(),
        )))
    }

    #[test]
    fn additive_static_characteristics_keep_types_subtypes_and_layers() {
        let changes = [
            lower(&ir::Change::AddCardType(CardType::Creature)),
            lower(&ir::Change::SetBasePowerToughness {
                power: Some(ir::Expr::Constant(7)),
                toughness: Some(ir::Expr::Constant(5)),
            }),
            lower(&ir::Change::Subtypes(ir::SubtypeEdit::Add(vec![
                oracle_ir_grammar::model::mtg_types::SubType::Giant,
                oracle_ir_grammar::model::mtg_types::SubType::Elemental,
            ]))),
            lower(&ir::Change::Colors {
                mode: ir::ChangeMode::Set,
                colors: vec![ir::ManaColor::Red, ir::ManaColor::Green],
            }),
            Change::Keyword(crate::GrantedKeyword::Haste),
        ];
        let node = combine(land_selector(), &changes).unwrap();
        assert!(node.effects.is_empty());
        let contribution = node.contribution.as_ref().unwrap();
        assert_eq!(contribution.selector.permanent_types, [PermanentType::Land]);
        assert_eq!(contribution.keywords, [crate::GrantedKeyword::Haste]);
        let expected = [
            Effect::ChangeCardTypes {
                card_types: vec![PermanentType::Creature],
                subtype: Some("Giant".into()),
                type_change: CardTypeChangeMode::RetainExisting,
            },
            Effect::ChangeCardTypes {
                card_types: Vec::new(),
                subtype: Some("Elemental".into()),
                type_change: CardTypeChangeMode::RetainExisting,
            },
            Effect::SetColors(vec![ManaColor::Red, ManaColor::Green]),
            Effect::SetBasePowerToughness {
                power: 7,
                toughness: 5,
            },
            Effect::GrantKeyword(crate::GrantedKeyword::Haste),
        ];
        assert_eq!(
            node.program,
            crate::compiler_static_selected::static_selected_permanent_effects_program(&expected)
        );
        let kinds: Vec<_> = node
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
        assert_eq!(
            kinds,
            [
                ContributionKind::ChangeCardTypes,
                ContributionKind::ChangeCardTypes,
                ContributionKind::SetColorSet,
                ContributionKind::SetBasePowerToughness,
                ContributionKind::GrantKeyword
            ]
        );
    }

    #[test]
    fn additive_static_refuses_unrepresentable_and_conflicting_operands() {
        let add = lower(&ir::Change::AddCardType(CardType::Creature));
        // "All permanents are artifacts" needs no type predicate, but an
        // untyped selection admits no other change.
        let any = Affected::Selector(Box::new(selector(Vec::new(), Atoms::default())));
        assert!(combine(any.clone(), std::slice::from_ref(&add)).is_some());
        assert!(
            combine(
                any,
                &[add.clone(), Change::Keyword(crate::GrantedKeyword::Haste)]
            )
            .is_none()
        );
        let base = lower(&ir::Change::SetBasePowerToughness {
            power: Some(ir::Expr::Constant(1)),
            toughness: Some(ir::Expr::Constant(1)),
        });
        assert!(combine(land_selector(), &[add.clone(), add.clone()]).is_none());
        assert!(combine(land_selector(), &[add.clone(), base.clone(), base]).is_none());
        // One base value is a change of its own, which an animation cannot
        // hold. A computed one has no constant for the static program.
        let power_only = lower(&ir::Change::SetBasePowerToughness {
            power: Some(ir::Expr::Constant(1)),
            toughness: None,
        });
        assert!(matches!(
            power_only,
            Change::Replace(Replacement::BasePower(1))
        ));
        assert!(combine(land_selector(), &[add.clone(), power_only]).is_none());
        assert!(
            super::super::lower_change(
                &mut Lowering::default(),
                &ir::Change::SetBasePowerToughness {
                    power: Some(ir::Expr::AnnouncedX),
                    toughness: None
                }
            )
            .is_err()
        );
        assert!(
            combine(
                land_selector(),
                &[add.clone(), Change::Replace(Replacement::Abilities)]
            )
            .is_some()
        );
        // The removal would also take an ability that the text grants first.
        assert!(
            combine(
                land_selector(),
                &[
                    Change::Keyword(crate::GrantedKeyword::Haste),
                    add,
                    Change::Replace(Replacement::Abilities)
                ]
            )
            .is_none()
        );
    }

    #[test]
    fn additive_static_normal_compilation_uses_nodes() {
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for (type_line, text, keywords) in [
            (
                "Enchantment — Aura",
                "Enchant artifact\nEnchanted artifact is a creature with base power and toughness 5/5 in addition to its other types.",
                true,
            ),
            (
                "Enchantment",
                "All lands are 2/2 creatures that are still lands.",
                false,
            ),
            (
                "Enchantment — Aura",
                "Enchant Mountain\nEnchanted Mountain is a 7/7 red Giant creature with haste. It's still a land.",
                true,
            ),
        ] {
            let mut source = probe_source(type_line, text);
            if keywords {
                source.keywords = vec!["Enchant".to_owned()];
            }
            let (path, compiled) = grammar.compile_with_path(&source, &rules);
            assert_eq!(path, CompilePath::Node, "{text}: {compiled:?}");
            let compiled = compiled.unwrap();
            let ability = compiled
                .abilities
                .iter()
                .find(|ability| ability.static_selector.is_some())
                .expect("animation metadata");
            assert!(ability.program.operations.iter().any(|operation| matches!(
                operation,
                Operation::EmitContribution {
                    kind: ContributionKind::ChangeCardTypes,
                    ..
                }
            )));
            assert!(ability.program.operations.iter().any(|operation| matches!(
                operation,
                Operation::EmitContribution {
                    kind: ContributionKind::SetBasePowerToughness,
                    ..
                }
            )));
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled))
                .expect("animation links");
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("animation catalog");
            vizier_content_magic::validate_catalog(&catalog, &linked).expect("valid catalog");
        }
    }
}
