//! A static ability with a type-layer contribution. Each change is one or
//! more effects over the same live selector, and each effect applies in its
//! own layer (rule 613.1). The work is linear in the contributions.

use super::super::characteristic_changes::Characteristic;
use super::super::subtype_change::Edit;
use super::{Affected, Change, ColorChange, NodeStatic, Replacement, selected_contribution};
use crate::gather::Gather as _;
use crate::{
    CardTypeChangeMode as Mode, ManaColor, PermanentType, StaticPermanentEffect as Effect,
};
use vizier_content_magic::CounterKind;
use vizier_rules::{ContributionKind, Operation, Program, Register, ValueType};

/// The card types and subtypes of one change (rule 205.1).
fn types(mask: u8, mode: Mode, subtype: Option<&str>) -> Effect {
    Effect::ChangeCardTypes {
        card_types: Characteristic::card_types(mask).gather(),
        subtype: subtype.map(str::to_owned),
        type_change: mode,
    }
}

/// The literal subtype edit of one change. The first name of a replacement
/// removes the old subtypes.
fn subtypes(edit: &Edit) -> Vec<Effect> {
    let each = |first: Mode, mask: u8, names: &[&str]| {
        names
            .iter()
            .enumerate()
            .map(|(index, name)| {
                if index == 0 {
                    types(mask, first, Some(name))
                } else {
                    types(0, Mode::RetainExisting, Some(name))
                }
            })
            .gather::<Vec<_>>()
    };
    match edit {
        Edit::Creature { mode, names } => each(*mode, 0, names),
        Edit::Added(names) => each(Mode::RetainExisting, 0, names),
        Edit::Removed(names) => names
            .iter()
            .map(|name| types(0, Mode::RemoveSubtype, Some(name)))
            .gather(),
        Edit::ClearCreatureTypes => vec![types(0, Mode::ClearCreatureSubtypes, None)],
        Edit::ReplaceOf(kind, names) => {
            let clear = types(kind.runtime_bit(), Mode::ClearSubtypesOfCardType, None);
            std::iter::once(clear)
                .chain(
                    names
                        .iter()
                        .map(|name| types(0, Mode::RetainExisting, Some(name))),
                )
                .gather()
        }
        Edit::Land(lands) => {
            let names = lands
                .iter()
                .map(|land| land.oracle_name())
                .gather::<Vec<_>>();
            each(
                Mode::ReplaceLandSubtypes,
                PermanentType::Land.runtime_bit(),
                &names,
            )
        }
    }
}

fn contribution(value: &Characteristic) -> Effect {
    match value {
        Characteristic::Types {
            mask,
            mode,
            subtype,
        } => types(*mask, *mode, *subtype),
        Characteristic::SourceChoice { land, mode } => Effect::SourceChosenSubtype {
            land: *land,
            type_change: *mode,
        },
        Characteristic::Supertype {
            supertype,
            added: true,
        } => Effect::GrantSupertype(*supertype),
        Characteristic::Supertype {
            supertype,
            added: false,
        } => Effect::RemoveSupertype(*supertype),
    }
}

/// The effects of one change, or `None` if this program cannot hold it.
pub(super) fn effects(change: &Change) -> Option<Vec<Effect>> {
    let effects = match change {
        Change::Characteristic(contributions) => contributions.iter().map(contribution).gather(),
        Change::Pump(power, toughness) => vec![Effect::ModifyPowerToughness {
            power: *power,
            toughness: *toughness,
        }],
        Change::Keyword(keyword) => vec![Effect::GrantKeyword(*keyword)],
        Change::RemoveKeyword(keyword) => vec![Effect::RemoveKeyword(*keyword)],
        Change::Replace(Replacement::Base(power, toughness)) => {
            vec![Effect::SetBasePowerToughness {
                power: *power,
                toughness: *toughness,
            }]
        }
        Change::Replace(Replacement::BasePower(power)) => vec![Effect::SetBasePower(*power)],
        Change::Replace(Replacement::BaseToughness(toughness)) => {
            vec![Effect::SetBaseToughness(*toughness)]
        }
        Change::Replace(Replacement::AddCardType(kind)) => {
            vec![types(kind.runtime_bit(), Mode::RetainExisting, None)]
        }
        Change::Replace(Replacement::CardTypes(mask)) => vec![types(*mask, Mode::Replace, None)],
        Change::Replace(Replacement::Artifact(name)) => vec![types(
            PermanentType::Artifact.runtime_bit(),
            Mode::Replace,
            Some(name),
        )],
        Change::Replace(Replacement::Abilities) => vec![Effect::RemoveAllAbilities],
        Change::Colors(ColorChange::Set(mask)) => vec![Effect::SetColors(
            ManaColor::ALL
                .into_iter()
                .filter(|color| color.runtime_bit() & mask != 0)
                .gather(),
        )],
        Change::Colors(ColorChange::Add(mask)) => ManaColor::ALL
            .into_iter()
            .filter(|color| color.runtime_bit() & mask != 0)
            .map(Effect::AddColor)
            .gather(),
        Change::Subtypes(edit) => subtypes(edit),
        // The program holds the new name as a string, and the change holds
        // only its hash.
        Change::Replace(Replacement::Name(_))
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
        | Change::ProtectionMulticolored => return None,
    };
    Some(effects)
}

/// `source_creature` states that the card of the ability is a creature.
pub(super) fn combine(
    affected: Affected,
    changes: &[Change],
    source_creature: bool,
) -> Option<NodeStatic> {
    let pumps = changes
        .iter()
        .any(|change| matches!(change, Change::Pump(..)));
    let selector = match affected {
        Affected::Selector(selector) => *selector,
        // A creature card changes its own power and toughness while it is a
        // creature (rule 208.3).
        Affected::Source if pumps && source_creature => {
            super::source_selector(vec![PermanentType::Creature])
        }
        Affected::Source => super::source_selector(Vec::new()),
        Affected::SourceSpell
        | Affected::CastSpell(_)
        | Affected::PreviousAttack
        | Affected::FirstLandType
        | Affected::CreaturePowerBelowSource
        | Affected::LandwalkCreatures => return None,
    };
    // Power and toughness matter only for a creature (rule 208.3).
    let creature = selector.permanent_types == [PermanentType::Creature];
    if !creature && pumps {
        return None;
    }
    let mut all = Vec::new();
    let mut keywords = Vec::new();
    let mut counter_base = None;
    for change in changes {
        if let Change::CounterBase(kind) = change {
            if counter_base.replace(*kind).is_some() {
                return None;
            }
            continue;
        }
        let next = effects(change)?;
        keywords.extend(next.iter().filter_map(|effect| {
            if let Effect::GrantKeyword(keyword) = effect {
                Some(*keyword)
            } else {
                None
            }
        }));
        // The loss of abilities comes before the grants of this ability.
        if matches!(change, Change::Replace(Replacement::Abilities)) {
            all.splice(0..0, next);
        } else {
            all.extend(next);
        }
    }
    if all.is_empty() || all.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return None;
    }
    let mut program =
        crate::compiler_static_selected::static_selected_permanent_effects_program(&all);
    if let Some(kind) = counter_base {
        // The type change of the ability chooses the objects (rule 613.6).
        if !all
            .iter()
            .any(|effect| matches!(effect, Effect::ChangeCardTypes { .. }))
        {
            return None;
        }
        counter_count_base(&mut program, kind)?;
    }
    Some(selected_contribution(selector, program, keywords, false))
}

/// Whether the ability has a contribution that only this program holds. One
/// base value alone keeps the other value (rule 613.4b), and a base value
/// from each object's counters joins the type change beside it.
pub(super) fn owns(changes: &[Change]) -> bool {
    changes.iter().any(|change| {
        matches!(
            change,
            Change::Characteristic(_)
                | Change::CounterBase(_)
                | Change::Replace(Replacement::BasePower(_) | Replacement::BaseToughness(_))
        )
    })
}

/// Add the base power and toughness from each object's own counters.
fn counter_count_base(program: &mut Program, kind: CounterKind) -> Option<()> {
    let next = program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ConstInt { out, .. } | Operation::ConstBool { out, .. } = operation {
                Some(out.index)
            } else {
                None
            }
        })
        .max()
        .map_or(Some(0), |index| index.checked_add(1))?;
    let tag = Register::new(next, ValueType::Int);
    let end = program.operations.len().checked_sub(1)?;
    program.operations.splice(
        end..end,
        [
            Operation::ConstInt {
                out: tag,
                value: kind.runtime_tag(),
            },
            Operation::EmitContribution {
                kind: ContributionKind::SetBasePowerToughnessToCounterCount,
                inputs: vec![tag],
            },
        ],
    );
    Some(())
}
