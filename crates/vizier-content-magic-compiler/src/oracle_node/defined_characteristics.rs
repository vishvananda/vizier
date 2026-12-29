//! A characteristic-defining ability that states colors or subtypes of its
//! own object (rule 604.3). The engine applies it to the base
//! characteristics in every zone, before the other effects of layers 4 and 5.

use oracle_ir_grammar::model::ir;
use vizier_content_magic::DefinedChoice;
use vizier_rules::{ContributionKind, Operation, ProgramKind};

use super::NodeStatic;
use super::context::{AbilityOrigin, Lowered, Lowering, NodeCapability};
use super::emit::Emitter;
use super::subtype_change;
use crate::gather::Gather as _;
use crate::{CardTypeChangeMode, EntryValueKind};

#[derive(Clone, Copy, Default)]
struct Statement {
    colors: u8,
    choice: Option<DefinedChoice>,
    subtypes: [i64; 4],
}

/// The statement of one change, or `None` for a change that no defining
/// ability of this reader states.
pub(super) fn lower(lowering: &mut Lowering, change: &ir::Change) -> Option<Lowered<NodeStatic>> {
    let statement = statement(lowering, change)?;
    // The engine reads the abilities an object has as printed or copied, not
    // the ones an effect gives it.
    if !matches!(lowering.origin, AbilityOrigin::Printed) {
        return Some(Err(lowering.refuse(
            "Change",
            change,
            NodeCapability::Engine("a defining ability that an effect gives"),
        )));
    }
    Some(Ok(node(statement)))
}

fn statement(lowering: &mut Lowering, change: &ir::Change) -> Option<Statement> {
    let entry = lowering.single_entry_value();
    let chosen = |choice| Statement {
        choice: Some(choice),
        ..Statement::default()
    };
    match change {
        ir::Change::Colors {
            mode: ir::ChangeMode::Set,
            colors,
        } => {
            let colors = super::static_ability::color_mask(colors).filter(|mask| *mask != 0)?;
            Some(Statement {
                colors,
                ..Statement::default()
            })
        }
        ir::Change::ChosenColor {
            mode: ir::ChangeMode::Set,
        } if entry == Some(EntryValueKind::Color) => Some(chosen(DefinedChoice::Color)),
        ir::Change::ChosenType {
            kind: ir::ValueKind::CreatureType,
            mode: ir::ChangeMode::Add,
        } if entry == Some(EntryValueKind::CreatureType) => {
            Some(chosen(DefinedChoice::CreatureType))
        }
        // A land with no printed land type loses nothing when the chosen one
        // replaces its types (rule 305.7).
        ir::Change::ChosenType {
            kind: ir::ValueKind::LandType,
            mode,
        } if entry == Some(EntryValueKind::BasicLandType)
            && (matches!(mode, ir::ChangeMode::Add) || !lowering.printed_land_type) =>
        {
            Some(chosen(DefinedChoice::BasicLandType))
        }
        // The changeling keyword states the same, but this ability is not
        // that keyword.
        ir::Change::AllCreatureTypes => Some(chosen(DefinedChoice::EveryCreatureType)),
        ir::Change::Subtypes(edit) => {
            let subtype_change::Edit::Creature {
                mode: CardTypeChangeMode::RetainExisting,
                names,
            } = subtype_change::lower(lowering, edit).ok()?
            else {
                return None;
            };
            let tags: Vec<i64> = names
                .iter()
                .map(|name| vizier_content_magic::characteristic_subtype_tag(name))
                .gather::<Option<_>>()?;
            let mut subtypes = [0; 4];
            if tags.len() > subtypes.len() {
                return None;
            }
            subtypes[..tags.len()].copy_from_slice(&tags);
            Some(Statement {
                subtypes,
                ..Statement::default()
            })
        }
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
        | ir::Change::RemoveCardType(..)
        | ir::Change::AddSupertype(..)
        | ir::Change::SetCardTypes(..)
        | ir::Change::GrantKeyword(..)
        | ir::Change::GrantAbility(..)
        | ir::Change::RemoveAllAbilities
        | ir::Change::SetController(..)
        | ir::Change::RemoveSupertype(..)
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
        | ir::Change::LandTypes { .. }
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

fn node(statement: Statement) -> NodeStatic {
    let mut emitter = Emitter::default();
    let inputs: Vec<_> = [
        i64::from(statement.colors),
        statement.choice.map_or(0, DefinedChoice::tag),
        statement.subtypes[0],
        statement.subtypes[1],
        statement.subtypes[2],
        statement.subtypes[3],
    ]
    .into_iter()
    .map(|value| emitter.constant(value))
    .gather();
    emitter.push(Operation::EmitContribution {
        kind: ContributionKind::DefineCharacteristics,
        inputs,
    });
    let mut node = super::static_ability::source_contribution(
        emitter.finish(ProgramKind::ContinuousContribution),
        Vec::new(),
        false,
    );
    node.zones = Some(vec![crate::AbilityZone::Any]);
    node
}
