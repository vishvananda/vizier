//! Craft pays mana, exiles its source and materials, then returns it transformed (702.167).
use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::{NodeAbility, NodeActivated, NodeBody};
use super::group::{GroupKind, NodeGroup, NodePart};
use crate::{
    ActivationSourceDisposition, ActivationTiming, AdditionalCostExtension, AdditionalCostSpec,
    ManaCostExpr,
};
use oracle_ir_grammar::model::ir;

/// A craft material is one card type, one subtype, any permanent, or a
/// nonland with an activated ability. No recipe combines other properties or
/// relates the materials to each other.
const MATERIAL_GAP: &str = "craft material of combined or related properties";

pub(super) fn lower(
    lowering: &mut Lowering,
    materials: &ir::Operand,
    count: Option<&(ir::Comparison, ir::Expr)>,
    cost: &ir::Operand,
) -> Lowered<NodeAbility> {
    let recipe = super::craft_vocabulary::recipe(materials, count).ok_or_else(|| {
        lowering.refuse(
            "Ability::Craft",
            materials,
            NodeCapability::Engine(MATERIAL_GAP),
        )
    })?;
    let ir::Operand::List(operands) = cost else {
        return Err(lowering.refuse(
            "Ability::Craft",
            cost,
            NodeCapability::Engine("craft cost that is not a mana cost"),
        ));
    };
    let mana = operands
        .iter()
        .map(super::craft_vocabulary::mana_symbol)
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| {
            lowering.refuse(
                "Ability::Craft",
                cost,
                NodeCapability::Engine("craft cost that is not a mana cost"),
            )
        })?;
    let mut activation = super::activation::empty();
    activation.mana_cost = Some(ManaCostExpr { symbols: mana });
    activation.source_disposition = ActivationSourceDisposition::Exile;
    activation.timing = ActivationTiming::Sorcery;
    activation
        .additional_costs
        .push(AdditionalCostSpec::Extension(
            AdditionalCostExtension::CraftMaterials(recipe),
        ));
    let ability = NodeAbility::Activated(NodeActivated {
        activation,
        body: NodeBody::from_program(vizier_content_magic::craft::return_transformed()),
        mana_ability: false,
        keyword: Some("Craft"),
        equip: false,
    });
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword: "Craft",
        listed: true,
        declaration: None,
        parts: vec![NodePart::new(
            ability,
            "keyword.craft",
            "craft.return_transformed",
        )],
        catalog: None,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PermanentType;
    use crate::oracle_node::CompilePath;
    use vizier_content_magic::craft::{CraftMaterial, CraftRecipe};

    #[test]
    fn typed_recipes_lower_without_bridge_and_link_to_the_catalog() {
        let source = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cards/foundation-craft.jsonl"
        ));
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let cases = [
            (
                "00000000-0000-4000-8000-000000c16701",
                vec![CraftMaterial::PermanentType(PermanentType::Artifact)],
                false,
                false,
            ),
            (
                "00000000-0000-4000-8000-000000c16702",
                vec![CraftMaterial::PermanentType(PermanentType::Artifact); 2],
                false,
                false,
            ),
            (
                "00000000-0000-4000-8000-000000c16703",
                vec![CraftMaterial::PermanentType(PermanentType::Creature)],
                false,
                false,
            ),
            (
                "00000000-0000-4000-8000-000000c16704",
                ["Dinosaur", "Merfolk", "Pirate", "Vampire"]
                    .into_iter()
                    .map(|name| CraftMaterial::Subtype(name.to_owned()))
                    .collect(),
                false,
                false,
            ),
            (
                "00000000-0000-4000-8000-000000c16705",
                vec![CraftMaterial::PermanentType(PermanentType::Creature); 4],
                false,
                true,
            ),
            (
                "00000000-0000-4000-8000-000000c16706",
                vec![CraftMaterial::PermanentType(PermanentType::Creature)],
                true,
                false,
            ),
        ];
        for (id, materials, repeat_last, distinct_creature_types) in cases {
            let source = source.lines().find(|line| line.contains(id)).unwrap();
            let source = serde_json::from_str(source).unwrap();
            let (path, card) = compiler.compile_with_path(&source, &rules);
            assert_eq!(path, CompilePath::Node, "{id}: {card:?}");
            let card = card.unwrap();
            let ability = &card.abilities[0];
            assert!(ability.spec.effects.is_empty());
            assert_eq!(
                ability.program,
                vizier_content_magic::craft::return_transformed()
            );
            assert_eq!(
                ability.spec.additional_costs,
                vec![AdditionalCostSpec::Extension(
                    AdditionalCostExtension::CraftMaterials(CraftRecipe {
                        materials,
                        repeat_last,
                        distinct_creature_types
                    })
                )]
            );
            let activation = ability.spec.activation.as_ref().unwrap();
            assert_eq!(
                activation.source_disposition,
                ActivationSourceDisposition::Exile
            );
            assert_eq!(activation.timing, ActivationTiming::Sorcery);
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        }
    }

    #[test]
    fn malformed_costs_and_unknown_materials_are_refused() {
        let bad_material = ir::Operand::Term {
            family: "Craftable".into(),
            form: "AnyCard".into(),
            operands: vec![ir::Operand::Bool(true)],
        };
        let good_material = ir::Operand::Term {
            family: "Craftable".into(),
            form: "AnyCard".into(),
            operands: vec![],
        };
        let bad_mana = ir::Operand::List(vec![ir::Operand::Term {
            family: "ManaSymbol".into(),
            form: "ManaCostGeneric".into(),
            operands: vec![ir::Operand::Integer(-1)],
        }]);
        for (materials, count, cost, gap) in [
            (
                &bad_material,
                None,
                &ir::Operand::List(vec![]),
                NodeCapability::Engine(MATERIAL_GAP),
            ),
            (
                &good_material,
                Some((ir::Comparison::Equal, ir::Expr::Constant(0))),
                &ir::Operand::List(vec![]),
                NodeCapability::Engine(MATERIAL_GAP),
            ),
            (
                &good_material,
                Some((ir::Comparison::Equal, ir::Expr::Constant(33))),
                &ir::Operand::List(vec![]),
                NodeCapability::Engine(MATERIAL_GAP),
            ),
            (
                &good_material,
                Some((ir::Comparison::Equal, ir::Expr::AnnouncedX)),
                &ir::Operand::List(vec![]),
                NodeCapability::Engine(MATERIAL_GAP),
            ),
            (
                &good_material,
                None,
                &bad_mana,
                NodeCapability::Engine("craft cost that is not a mana cost"),
            ),
        ] {
            let mut lowering = Lowering::default();
            assert!(lower(&mut lowering, materials, count.as_ref(), cost).is_err());
            assert_eq!(lowering.into_refusals()[0].capability, gap);
        }
    }
}
