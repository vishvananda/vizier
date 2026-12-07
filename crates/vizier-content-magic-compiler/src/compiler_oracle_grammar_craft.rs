//! Craft costs and effects scoped to the material cards of the linked ability.

use oracle_ir_grammar::model::ir;
use vizier_content_magic::craft::{CraftMaterial, CraftRecipe};

use super::{
    Lowered, activation, player_rules, single_operation, unannounced, without_presentation,
};
use crate::{ManaCostExpr, ManaKind, ManaSymbol, PermanentType};

pub(in crate::compiler::oracle_grammar) fn front(ability: &ir::Ability) -> Option<Lowered> {
    let ir::Ability::Craft {
        materials,
        count,
        cost,
    } = without_presentation(ability)
    else {
        return None;
    };
    let recipe = recipe(materials, count.as_ref())?;
    let ir::Operand::List(mana) = cost.as_ref() else {
        return None;
    };
    let symbols = mana.iter().map(mana_symbol).collect::<Option<Vec<_>>>()?;
    let activation = crate::ability_spec::ordinary_activation(ManaCostExpr { symbols }, false);
    Some(crate::compiler_craft::craft_activation(activation, recipe))
}

fn recipe(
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

pub(in crate::compiler::oracle_grammar) fn back(ability: &ir::Ability) -> Option<Lowered> {
    use ir::{Ability, Change, EffectSubjects, ObjectRef::Source, ObjectSet, StaticKind};
    if opponent_nonland_then_optional_crafted_attacker(ability) {
        const MECHANIC: &str = "trigger.attack_sacrifice_then_crafted_attacker";
        let ast = crate::ability_spec::trigger_ast(
            crate::compiler_triggers::source_attack_draw::source_attack_trigger(),
            vec![crate::EffectSpec::SimultaneousSacrifice {
                pair: vizier_content_magic::crafted_attacker_program::OPPONENT_NONLAND,
                followup: Some(
                    crate::compiler_simultaneous_sacrifice::Followup::OptionalCraftedAttacker,
                ),
            }],
        );
        return Some((ast, MECHANIC, MECHANIC));
    }
    match without_presentation(ability) {
        Ability::Static {
            kind: StaticKind::Ordinary,
            affected: EffectSubjects::Objects(ObjectSet::One(Source)),
            changes,
        } => acquired_abilities(changes),
        Ability::Static {
            kind:
                StaticKind::CharacteristicDefining {
                    keyword: None,
                    contributes_to_color_identity: true,
                },
            affected: EffectSubjects::Objects(ObjectSet::One(Source)),
            changes,
        } => {
            let [Change::SetBasePowerToughness { power, toughness }] = changes.as_slice() else {
                return None;
            };
            let material_colors = |expr: &ir::Expr| {
                matches!(expr, ir::Expr::CountDistinct { objects, property: ir::DistinctProperty::Colors }
                if material_cards(objects))
            };
            let count = vizier_content_magic::CharacteristicExpression::Count(
                crate::CharacteristicCount::CraftedMaterialColors,
            );
            (material_colors(power.as_ref()?) && material_colors(toughness.as_ref()?))
                .then(|| crate::characteristic_count::definition_ast(count.clone(), Some(count)))
        }
        Ability::Activated {
            origin: ir::ActivationOrigin::Ordinary,
            cost,
            limits,
            announcement,
            body,
        } => mana(cost, limits, announcement, body),
        _ => None,
    }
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
            if family == "CreatureType"
                && crate::compiler_clause_parts::recognized_creature_subtype(form) =>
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

fn activated_ability(operand: &ir::Operand) -> bool {
    matches!(operand, ir::Operand::Term { family, form, operands }
        if family == "CheckHasable" && form == "ActivatedAbility" && operands.is_empty())
}

fn mana_symbol(operand: &ir::Operand) -> Option<ManaSymbol> {
    if let Some(amount) = player_rules::generic_cost_amount(operand) {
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

fn material_cards(objects: &ir::ObjectSet) -> bool {
    matches!(
        objects,
        ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Card,
            scope: ir::ZoneScope::Shared(ir::EventZone::Exile),
            filter: ir::ObjectFilter::ExiledWith(ir::ObjectRef::Source),
        }
    )
}

fn acquired_abilities(changes: &[ir::Change]) -> Option<Lowered> {
    let [
        ir::Change::GainAbilitiesOf {
            objects,
            kinds,
            once_each_turn: true,
            spend_as: None,
        },
    ] = changes
    else {
        return None;
    };
    let ir::Operand::List(kinds) = kinds.as_ref() else {
        return None;
    };
    (material_cards(objects) && matches!(kinds.as_slice(), [ability] if activated_ability(ability)))
        .then(crate::compiler_craft::crafted_abilities)
}

fn mana(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let ir::Operation::AddMana {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        mana:
            ir::ManaProduction::ColorsAmong {
                each: true,
                objects,
            },
        restriction: None,
    } = single_operation(body)?
    else {
        return None;
    };
    if !unannounced(announcement)
        || !material_cards(objects)
        || !matches!(cost.parts.as_slice(), [ir::CostPart::TapSymbol])
    {
        return None;
    }
    Some(crate::compiler_craft::crafted_colors_mana(
        activation::fixed_activation(cost, limits)?,
    ))
}

pub(super) fn activation_copy(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{ObjectFilter, PlayerRef::AbilityController, PlayerSet::One};
    let ir::EventSpec::Activated {
        players: One(AbilityController),
        abilities: ObjectFilter::Not(filter),
    } = event
    else {
        return None;
    };
    (unannounced(announcement)
        && matches!(filter.as_ref(), ObjectFilter::OnStack(ir::StackTrait::Mana))
        && matches!(single_operation(body)?, ir::Operation::CopyOnStack {
            actor: One(AbilityController), card: None, exceptions,
            object: ir::ObjectRef::EventStackObject, targets: ir::NewTargets::May,
            times: ir::Expr::Constant(1),
        } if exceptions.is_empty()))
    .then(crate::compiler_copy_activation::copy_nonmana_activated_ability)
}

/// Match the exact sequence and receiver of the two staged choices.
fn opponent_nonland_then_optional_crafted_attacker(ability: &ir::Ability) -> bool {
    use ir::{
        Instruction, ObjectFilter as Filter, ObjectKind, ObjectRef, ObjectSet, Operation,
        PlayerRef, PlayerSet,
    };
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::Ability::Triggered {
        event,
        intervening_if: None,
        limits,
        announcement,
        body,
    } = without_presentation(ability)
    else {
        return false;
    };
    if !super::is_source_attack(event)
        || limits.total.is_some()
        || limits.per_turn.is_some()
        || !unannounced(announcement)
    {
        return false;
    }
    let [
        Instruction::Effect {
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
        },
        Instruction::Optional {
            decider: PlayerRef::AbilityController,
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    if !matches!(excluded.as_ref(), Filter::CardType(CardType::Land)) {
        return false;
    }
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
        && result.0 == selected.0
        && qualifiers.is_empty()
        && enters_tapped_attacking(destination)
}

fn enters_tapped_attacking(destination: &ir::MovementDestination) -> bool {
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

#[cfg(test)]
mod crafted_attacker_source_tests {
    use super::*;

    #[test]
    fn pinned_grim_captain_attack_requires_sequential_optional_craft_return() {
        let exact: serde_json::Value =
            serde_json::from_str(include_str!("testdata/grim-captain-v240-attack.json")).unwrap();
        let ability =
            |value: serde_json::Value| serde_json::from_value::<ir::Ability>(value).unwrap();
        assert!(opponent_nonland_then_optional_crafted_attacker(&ability(
            exact.clone()
        )));
        let mut bad = exact.clone();
        bad["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["objects"]["args"]["filter"] =
            serde_json::json!({"kind":"CardType","args":"Creature"});
        assert!(!opponent_nonland_then_optional_crafted_attacker(&ability(
            bad
        )));
        let mut bad = exact.clone();
        bad["args"]["body"]["instructions"][1]["args"]["body"]["instructions"][1]["args"]["operation"]
            ["args"]["objects"]["args"] = 1.into();
        assert!(!opponent_nonland_then_optional_crafted_attacker(&ability(
            bad
        )));
        let mut bad = exact;
        bad["args"]["body"]["instructions"][1]["args"]["body"]["instructions"][1]["args"]["operation"]
            ["args"]["destination"]["Battlefield"]["arrival"]["tapped"] = false.into();
        assert!(!opponent_nonland_then_optional_crafted_attacker(&ability(
            bad
        )));
    }
}
