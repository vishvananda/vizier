//! Owner of the type-layer changes of `ir::Change` (rules 205 and 613.1d).
//!
//! A change says what changes. Its affected set and its duration are other
//! operands. A static ability and a resolving effect read a change here and
//! emit the same engine operands.
//!
//! "Becomes" replaces and "in addition" adds. The two keep their own modes.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::{ir, mtg_types};
use vizier_content_magic::LandType;

use super::context::{Lowered, Lowering, NodeCapability};
use super::vocabulary;
use crate::gather::Gather as _;
use crate::{CardTypeChangeMode as Mode, PermanentType, Supertype};

/// One contribution of the type layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Characteristic {
    /// The operands of `ChangeCardTypes`.
    Types {
        mask: u8,
        mode: Mode,
        subtype: Option<&'static str>,
    },
    /// The creature type or basic land type that was chosen for the source.
    SourceChoice { land: bool, mode: Mode },
    /// Supertypes change alone (rule 205.4b).
    Supertype { supertype: Supertype, added: bool },
}

impl Characteristic {
    pub(super) fn card_types(mask: u8) -> impl Iterator<Item = PermanentType> {
        PermanentType::ALL
            .into_iter()
            .filter(move |kind| mask & kind.runtime_bit() != 0)
    }
}

/// The card types that "becomes" names, and whether the prior types stay.
/// The artifact and creature pair keeps them (rule 205.1b).
pub(super) fn set_card_types(
    lowering: &mut Lowering,
    change: &ir::Change,
    types: &[mtg_types::CardType],
    exact: bool,
) -> Lowered<(u8, Mode)> {
    let mut mask = 0u8;
    for kind in types {
        let bit = permanent_type(lowering, change, kind)?.runtime_bit();
        if mask & bit != 0 {
            return Err(lowering.refuse("Change", change, NodeCapability::Slot("repeated type")));
        }
        mask |= bit;
    }
    if mask == 0 {
        return Err(lowering.refuse("Change", change, NodeCapability::Slot("empty type list")));
    }
    let pair = PermanentType::Artifact.runtime_bit() | PermanentType::Creature.runtime_bit();
    Ok((
        mask,
        if mask == pair && !exact {
            Mode::RetainExisting
        } else {
            Mode::Replace
        },
    ))
}

/// The engine changes permanent types only: `decode_operands` accepts no
/// other card type bit.
fn permanent_type(
    lowering: &mut Lowering,
    change: &ir::Change,
    kind: &mtg_types::CardType,
) -> Lowered<PermanentType> {
    vocabulary::permanent_type(kind).ok_or_else(|| {
        lowering.refuse(
            "Change",
            change,
            NodeCapability::Engine("type change of a card type that no permanent type bit names"),
        )
    })
}

fn supertype(value: &mtg_types::SuperType) -> Supertype {
    match value {
        mtg_types::SuperType::Basic => Supertype::Basic,
        mtg_types::SuperType::Legendary => Supertype::Legendary,
        mtg_types::SuperType::Ongoing => Supertype::Ongoing,
        mtg_types::SuperType::Snow => Supertype::Snow,
        mtg_types::SuperType::World => Supertype::World,
    }
}

/// Every land type of a scope (rules 205.3i and 305.6). A set of basic land
/// types replaces the land types and abilities of the land (rule 305.7). A
/// set of every nonbasic land type takes no nonbasic type away, so it only
/// adds.
fn land_types(
    lowering: &mut Lowering,
    change: &ir::Change,
    scope: &ir::LandTypeScope,
    mode: &ir::ChangeMode,
) -> Lowered<Vec<Characteristic>> {
    let land = PermanentType::Land.runtime_bit();
    let listed = LandType::ALL.into_iter().filter(|kind| {
        let basic = matches!(
            kind,
            LandType::Plains
                | LandType::Island
                | LandType::Swamp
                | LandType::Mountain
                | LandType::Forest
        );
        match scope {
            ir::LandTypeScope::All => true,
            ir::LandTypeScope::Basic => basic,
            ir::LandTypeScope::Nonbasic => !basic,
        }
    });
    let replaces = match (mode, scope) {
        (ir::ChangeMode::Add, _) | (ir::ChangeMode::Set, ir::LandTypeScope::Nonbasic) => false,
        (ir::ChangeMode::Set, ir::LandTypeScope::Basic) => true,
        (ir::ChangeMode::Set, ir::LandTypeScope::All) => {
            // `replace_land_subtypes` also removes the abilities, which only
            // a basic land type does (rule 305.7).
            return Err(lowering.refuse(
                "Change",
                change,
                NodeCapability::Engine("land type replacement that keeps abilities"),
            ));
        }
    };
    Ok(listed
        .enumerate()
        .map(|(index, kind)| {
            let first = replaces && index == 0;
            Characteristic::Types {
                mask: if first { land } else { 0 },
                mode: if first {
                    Mode::ReplaceLandSubtypes
                } else {
                    Mode::RetainExisting
                },
                subtype: Some(kind.oracle_name()),
            }
        })
        .gather())
}

/// The type-layer contributions of a change, or `None` for a change that
/// another owner reads. Card types that an effect adds, literal subtype edits
/// and replaced card types have their own readers.
pub(super) fn lower(
    lowering: &mut Lowering,
    change: &ir::Change,
) -> Option<Lowered<Vec<Characteristic>>> {
    let one = |mask, mode| {
        vec![Characteristic::Types {
            mask,
            mode,
            subtype: None,
        }]
    };
    let entry = lowering.single_entry_value();
    match change {
        ir::Change::AllCreatureTypes => Some(Ok(one(0, Mode::AllCreatureSubtypes))),
        ir::Change::ChosenType {
            kind: ir::ValueKind::CreatureType,
            mode,
        } if entry == Some(crate::EntryValueKind::CreatureType) => {
            Some(Ok(vec![Characteristic::SourceChoice {
                land: false,
                mode: match mode {
                    ir::ChangeMode::Add => Mode::RetainExisting,
                    ir::ChangeMode::Set => Mode::RetainCardTypesReplaceCreatureSubtypes,
                },
            }]))
        }
        // A land type that replaces the others is the attached-choice form.
        ir::Change::ChosenType {
            kind: ir::ValueKind::LandType,
            mode: ir::ChangeMode::Add,
        } if entry == Some(crate::EntryValueKind::BasicLandType) => {
            Some(Ok(vec![Characteristic::SourceChoice {
                land: true,
                mode: Mode::RetainExisting,
            }]))
        }
        ir::Change::RemoveCardType(kind) => Some(
            permanent_type(lowering, change, kind)
                .map(|kind| one(kind.runtime_bit(), Mode::RemoveCardTypes)),
        ),
        ir::Change::AddSupertype(value) => Some(Ok(vec![Characteristic::Supertype {
            supertype: supertype(value),
            added: true,
        }])),
        ir::Change::RemoveSupertype(value) => Some(Ok(vec![Characteristic::Supertype {
            supertype: supertype(value),
            added: false,
        }])),
        ir::Change::LandTypes { scope, mode } => Some(land_types(lowering, change, scope, mode)),
        ir::Change::Primitive { .. }
        | ir::Change::PlayerRule(..)
        | ir::Change::Rule(..)
        | ir::Change::Pump { .. }
        | ir::Change::DoubleStats { .. }
        | ir::Change::SetBasePowerToughness { .. }
        | ir::Change::Colors { .. }
        | ir::Change::ChosenAbility
        | ir::Change::ChosenColor { .. }
        | ir::Change::ChosenType { .. }
        | ir::Change::AddCardType(..)
        | ir::Change::Subtypes(..)
        | ir::Change::SetCardTypes(..)
        | ir::Change::GrantKeyword(..)
        | ir::Change::GrantAbility(..)
        | ir::Change::RemoveAllAbilities
        | ir::Change::SetController(..)
        | ir::Change::SwitchPowerToughness
        | ir::Change::EntersWithCounters { .. }
        | ir::Change::SpellCost(..)
        | ir::Change::CantBeCountered
        | ir::Change::ActivationRule(..)
        | ir::Change::LosesAbility(..)
        | ir::Change::SetLandType(..)
        | ir::Change::CopyOf { .. }
        | ir::Change::AddEnchantmentType(..)
        | ir::Change::SetName(..)
        | ir::Change::GainAbilitiesOf { .. }
        | ir::Change::ReplaceWord { .. }
        | ir::Change::Continuing { .. }
        | ir::Change::Copiable(..)
        | ir::Change::CreatureTypesOf { .. }
        | ir::Change::GrantAbilityIfAbsent(..)
        | ir::Change::AddNames(..)
        | ir::Change::ColorlessDamageSource
        | ir::Change::TextOf { .. }
        | ir::Change::Incorporate(..)
        | ir::Change::ColorOfMana { .. }
        | ir::Change::ChosenName
        | ir::Change::ReplaceCardTypes(..) => None,
    }
}
