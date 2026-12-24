//! Shared typed vocabulary for craft materials and mana operands.
use crate::{ManaKind, ManaSymbol, PermanentType};
use oracle_ir_grammar::model::ir;
use vizier_content_magic::craft::{CraftMaterial, CraftRecipe};

pub(crate) fn recipe(
    materials: &ir::Operand,
    count: Option<&(ir::Comparison, ir::Expr)>,
) -> Option<CraftRecipe<String>> {
    let distinct_creature_types = matches!(
        materials,
        ir::Operand::Term { family, form, operands }
            if family == "Craftable" && form == "DistinctCreatureTypes" && operands.is_empty()
    );
    let (materials, repeat_last) = if let ir::Operand::List(slots) = materials {
        if count.is_some() || slots.len() > 32 {
            return None;
        }
        (
            slots.iter().map(material).collect::<Option<Vec<_>>>()?,
            false,
        )
    } else {
        let (count, repeat_last) = match count {
            None => (1, false),
            Some((ir::Comparison::Equal, ir::Expr::Constant(value))) => (*value, false),
            Some((ir::Comparison::GreaterOrEqual, ir::Expr::Constant(value))) => (*value, true),
            Some(_) => return None,
        };
        let count = usize::try_from(count).ok().filter(|count| *count <= 32)?;
        let material = if distinct_creature_types {
            CraftMaterial::PermanentType(PermanentType::Creature)
        } else {
            material(materials)?
        };
        (vec![material; count], repeat_last)
    };
    let recipe = CraftRecipe {
        materials,
        repeat_last,
        distinct_creature_types,
    };
    recipe.valid().then_some(recipe)
}

fn material(operand: &ir::Operand) -> Option<CraftMaterial<String>> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = operand
    else {
        return None;
    };
    if family != "Craftable" {
        return None;
    }
    match (form.as_str(), operands.as_slice()) {
        ("AnyCard", []) => Some(CraftMaterial::Any),
        ("IsCardtype", [ir::Operand::Vocabulary { family, form }]) if family == "CardType" => {
            PermanentType::ALL
                .into_iter()
                .find(|kind| kind.oracle_name() == form)
                .map(CraftMaterial::PermanentType)
        }
        ("IsCreatureType", [ir::Operand::Vocabulary { family, form }])
            if family == "CreatureType" && vizier_content_magic::is_creature_subtype(form) =>
        {
            Some(CraftMaterial::Subtype(form.clone()))
        }
        // "An Island you control or an Island card from your graveyard".
        ("IsLandType", [ir::Operand::Vocabulary { family, form }])
            if family == "LandType" && vizier_content_magic::is_land_subtype(form) =>
        {
            Some(CraftMaterial::Subtype(form.clone()))
        }
        ("And", [first, second])
            if (nonland(first) && activated_ability_material(second))
                || (nonland(second) && activated_ability_material(first)) =>
        {
            Some(CraftMaterial::NonlandWithActivatedAbility)
        }
        _ => None,
    }
}

fn nonland(operand: &ir::Operand) -> bool {
    matches!(operand, ir::Operand::Term { family, form, operands }
        if family == "Craftable" && form == "IsNonCardtype"
            && matches!(operands.as_slice(), [ir::Operand::Vocabulary { family, form }]
                if family == "CardType" && form == "Land"))
}

fn activated_ability_material(operand: &ir::Operand) -> bool {
    matches!(operand, ir::Operand::Term { family, form, operands }
        if family == "Craftable" && form == "HasAbility"
            && matches!(operands.as_slice(), [ability] if activated_ability(ability)))
}

pub(crate) fn activated_ability(operand: &ir::Operand) -> bool {
    matches!(operand, ir::Operand::Term { family, form, operands }
        if family == "CheckHasable" && form == "ActivatedAbility" && operands.is_empty())
}

pub(crate) fn mana_symbol(operand: &ir::Operand) -> Option<ManaSymbol> {
    if let Some(amount) = super::vocabulary::generic_mana_operand(operand) {
        return Some(ManaSymbol::Generic(amount));
    }
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = operand
    else {
        return None;
    };
    if family != "ManaSymbol" || !operands.is_empty() {
        return None;
    }
    Some(ManaSymbol::Kind(match form.as_str() {
        "ManaCostW" => ManaKind::White,
        "ManaCostU" => ManaKind::Blue,
        "ManaCostB" => ManaKind::Black,
        "ManaCostR" => ManaKind::Red,
        "ManaCostG" => ManaKind::Green,
        "ManaCostC" => ManaKind::Colorless,
        _ => return None,
    }))
}

/// A second, optional choice observes the battlefield after every opponent
/// has sacrificed. Only material exiled with the attacking source may enter.
pub(crate) fn after_sacrifices(body: &ir::Program) -> bool {
    use ir::{
        Instruction, ObjectFilter as Filter, ObjectKind, ObjectRef, ObjectSet, Operation,
        PlayerRef, PlayerSet,
    };
    use oracle_ir_grammar::model::mtg_types::CardType;
    let [first, second] = body.instructions.as_slice() else {
        return false;
    };
    let Instruction::Effect {
        operation:
            Operation::Sacrifice {
                players: PlayerSet::OpponentsOf(PlayerRef::AbilityController),
                objects:
                    ObjectSet::Zone {
                        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                        kind: ObjectKind::Permanent,
                        filter: Filter::Not(excluded),
                    },
                choose: Some(ir::Count::AsManyAsCan(ir::Expr::Constant(1))),
            },
        ..
    } = first
    else {
        return false;
    };
    if !matches!(excluded.as_ref(), Filter::CardType(CardType::Land)) {
        return false;
    }
    let Instruction::Optional {
        decider: PlayerRef::AbilityController,
        body,
    } = second
    else {
        return false;
    };
    let [
        Instruction::Effect {
            operation:
                Operation::ChooseObjects {
                    player: PlayerRef::AbilityController,
                    objects:
                        ObjectSet::Zone {
                            scope: ir::ZoneScope::Shared(ir::EventZone::Exile),
                            kind: ObjectKind::Card,
                            filter: Filter::AllOf(filters),
                        },
                    count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
                    constraints,
                },
            result,
        },
        Instruction::Effect {
            operation:
                Operation::Move {
                    objects: ObjectSet::Selected(selected),
                    destination,
                    qualifiers,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    let linked_creature = matches!(
        filters.as_slice(),
        [
            Filter::CardType(CardType::Creature),
            Filter::ExiledWith(ObjectRef::Source)
        ] | [
            Filter::ExiledWith(ObjectRef::Source),
            Filter::CardType(CardType::Creature)
        ]
    );
    linked_creature
        && matches!(constraints.as_slice(), [ir::SelectionConstraint::CanMoveTo { destination }]
            if enters_tapped_attacking(destination))
        && result.0 != u32::MAX
        && result.0 == selected.0
        && qualifiers.is_empty()
        && enters_tapped_attacking(destination)
}

pub(crate) fn enters_tapped_attacking(destination: &ir::MovementDestination) -> bool {
    let ir::MovementDestination::Battlefield {
        controller: ir::EntryController::Player(ir::PlayerRef::AbilityController),
        arrival:
            ir::BattlefieldArrival {
                controller: None,
                tapped: true,
                counters,
                states,
            },
    } = destination
    else {
        return false;
    };
    counters.is_empty()
        && matches!(
            states.as_slice(),
            [ir::BattlefieldState::Attacking {
                player: None,
                or_planeswalker: false
            }]
        )
}
