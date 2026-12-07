//! Craft recipes and their shared typed resolution programs (CR 702.167).
use crate::{PermanentType, SubtypeId};
use std::collections::BTreeSet;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

/// Each slot requires a different material. An unbounded recipe repeats its
/// single material requirement; a distinct-types recipe requires a different creature type for
/// each of its materials, not merely different objects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CraftRecipe<S = SubtypeId> {
    pub materials: Vec<CraftMaterial<S>>,
    pub repeat_last: bool,
    pub distinct_creature_types: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CraftMaterial<S = SubtypeId> {
    Any,
    PermanentType(PermanentType),
    Subtype(S),
    NonlandWithActivatedAbility,
}

impl<S: PartialEq> CraftRecipe<S> {
    #[must_use]
    pub fn valid(&self) -> bool {
        !self.materials.is_empty()
            && self.materials.len() <= 32
            && (!self.repeat_last || self.materials.windows(2).all(|pair| pair[0] == pair[1]))
            && (!self.distinct_creature_types
                || (!self.repeat_last
                    && self.materials.iter().all(|m| {
                        matches!(m, CraftMaterial::PermanentType(PermanentType::Creature))
                    })))
    }
}

/// Hash a recipe and its typed material filters.
///
/// # Panics
/// Panics if the recipe has more than `u32::MAX` material slots.
pub fn hash_recipe<S>(
    hash: &mut vizier_core::CanonicalHasher,
    recipe: &CraftRecipe<S>,
    mut subtype: impl FnMut(&mut vizier_core::CanonicalHasher, &S),
) {
    hash.u32(u32::try_from(recipe.materials.len()).expect("bounded craft recipe"));
    hash.bool(recipe.repeat_last);
    hash.bool(recipe.distinct_creature_types);
    for material in &recipe.materials {
        match material {
            CraftMaterial::Any => hash.tag(0),
            CraftMaterial::PermanentType(kind) => {
                hash.tag(1);
                hash.tag(kind.runtime_bit());
            }
            CraftMaterial::NonlandWithActivatedAbility => hash.tag(3),
            CraftMaterial::Subtype(name) => {
                hash.tag(2);
                subtype(hash, name);
            }
        }
    }
}

#[must_use]
pub fn return_transformed() -> Program {
    action_program(
        ActionKind::ReturnCraftedSource,
        false,
        Capability::ZoneMoveProposal,
    )
}

#[must_use]
pub fn colors_mana() -> Program {
    counted_colors_mana(crate::CharacteristicCount::CraftedMaterialColor)
}

pub(crate) fn counted_colors_mana(
    selector_for: impl Fn(crate::ManaColor) -> crate::CharacteristicCount,
) -> Program {
    let player = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let mut operations = Vec::new();
    for (index, color) in (0_u16..5).zip([
        crate::ManaColor::White,
        crate::ManaColor::Blue,
        crate::ManaColor::Black,
        crate::ManaColor::Red,
        crate::ManaColor::Green,
    ]) {
        let selector = Register::new(2 + 3 * index, ValueType::Int);
        let count = Register::new(3 + 3 * index, ValueType::Int);
        let mana = Register::new(4 + 3 * index, ValueType::Int);
        operations.extend([
            Operation::ConstInt {
                out: selector,
                value: selector_for(color).runtime_tag(),
            },
            Operation::Query {
                out: count,
                kind: vizier_rules::QueryKind::ObjectCharacteristicCount,
                inputs: vec![source, selector],
            },
            Operation::ConstInt {
                out: mana,
                value: crate::mana_kind_program_tag(match color {
                    crate::ManaColor::White => crate::ManaKind::White,
                    crate::ManaColor::Blue => crate::ManaKind::Blue,
                    crate::ManaColor::Black => crate::ManaKind::Black,
                    crate::ManaColor::Red => crate::ManaKind::Red,
                    crate::ManaColor::Green => crate::ManaKind::Green,
                    crate::ManaColor::Colorless => crate::ManaKind::Colorless,
                }),
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: vec![player, mana, count],
                item_bound: 1,
                continuation_slot: None,
            },
        ]);
    }
    operations.push(Operation::Return);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::ActivatedCost,
        parameters: vec![player, source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::AddResource),
        ]),
        operations,
    }
}

fn action_program(action: ActionKind, player_input: bool, capability: Capability) -> Program {
    let source = Register::new(0, ValueType::Object);
    let player = Register::new(1, ValueType::Player);
    let inputs = if player_input {
        vec![source, player]
    } else {
        vec![source]
    };
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([capability, Capability::CoreAction(action)]),
        operations: vec![
            Operation::ApplyAction {
                kind: action,
                inputs,
                item_bound: 32,
                continuation_slot: None,
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn recipe_validation_refuses_ambiguous_repeated_slots() {
        let mut recipe = CraftRecipe::<SubtypeId> {
            materials: vec![CraftMaterial::Any],
            repeat_last: true,
            distinct_creature_types: false,
        };
        assert!(recipe.valid());
        recipe
            .materials
            .push(CraftMaterial::PermanentType(PermanentType::Creature));
        assert!(!recipe.valid());
        recipe.repeat_last = false;
        assert!(recipe.valid());
        recipe.distinct_creature_types = true;
        assert!(!recipe.valid());
        recipe.materials.clear();
        assert!(!recipe.valid());
    }
}
