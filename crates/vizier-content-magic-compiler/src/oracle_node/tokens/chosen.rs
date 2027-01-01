//! Linked choices on a token recipe (rules 111.3, 111.4 and 607.2d).
//!
//! The subtype also determines the name. Intern the family of ordinary
//! definitions once at compile time, in the order of the pinned creature
//! type vocabulary. The instruction supplies the color and any variable
//! size at resolution, before replacements inspect the prospective token.

use super::super::bindings::{Resolution, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::replacement::EntryChoice;
use super::{ir, values};
use vizier_rules::{ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, QueryKind};

pub(in crate::oracle_node) fn guarded(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Option<Lowered<()>> {
    use ir::Condition::ValueChosen;
    use ir::ValueKind::{Color, CreatureType};

    let ir::Condition::AllOf(terms) = condition else {
        return None;
    };
    if !matches!(
        terms.as_slice(),
        [ValueChosen(Color), ValueChosen(CreatureType)]
            | [ValueChosen(CreatureType), ValueChosen(Color)]
    ) || !otherwise.instructions.is_empty()
        || lowering.entry_value != Some(EntryChoice::CreatureTypeAndColor)
        || scope.resolution != Resolution::Activated
        || !scope.final_step
        || !scope.emitter.body_is_empty()
        || !scope.tokens.is_empty()
        || scope.bindings.announces()
    {
        return None;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::CreateTokens {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    tokens,
                    entry,
                },
            ..
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    let [token] = tokens.as_slice() else {
        return None;
    };
    let ir::TokenRecipe::Defined(definition) = &token.recipe else {
        return None;
    };
    if entry.tapped
        || entry.controller.is_some()
        || !entry.states.is_empty()
        || !entry.counters.is_empty()
        || !matches!(token.words, ir::TokenWords::CreatingEffect)
        || !matches!(definition.name, ir::TokenName::FromSubtypes)
        || !definition.chosen_color
        || !definition.chosen_creature_type
        || !definition.colors.is_empty()
        || !definition.subtypes.is_empty()
        || !definition.abilities.is_empty()
        || !definition.card_types.iter().any(|kind| {
            super::vocabulary::permanent_type(kind) == Some(crate::PermanentType::Creature)
        })
    {
        return None;
    }
    Some(lowering.field("then", |lowering| emit(lowering, scope, token, definition)))
}

fn emit(
    lowering: &mut Lowering,
    scope: &mut Scope,
    token: &ir::TokenSpec,
    definition: &ir::TokenDefinition,
) -> Lowered<()> {
    let source = scope.source_object().ok_or_else(|| {
        lowering.refuse(
            "TokenDefinition",
            definition,
            NodeCapability::Binding("source of the linked choices"),
        )
    })?;
    let player = scope.controller();
    let count = lowering.field("amount", |lowering| {
        super::count(lowering, scope, &token.amount)
    })?;
    scope.emitter.require(Capability::StateQuery);
    let color = values::query_int(scope, QueryKind::ObjectChosenColor, source);
    let mut inputs = vec![source, player, count, color];
    let mut types = vizier_content_magic::CREATURE_SUBTYPES.lines();
    let first = types.next().expect("pinned creature vocabulary");
    let template = super::described(lowering, definition, None, Some(first))?;
    if template.size_at_creation != [false; 2] {
        let (size, second) = super::given_size(lowering, scope, token)?;
        if second.is_some() {
            return Err(lowering.refuse(
                "TokenDefinition",
                definition,
                NodeCapability::Slot("two independent creation sizes and a chosen subtype"),
            ));
        }
        inputs.push(size);
    }
    scope.tokens.push(template.clone());
    for subtype in types {
        let mut variant = template.clone();
        variant.subtypes = vec![subtype.to_owned()];
        variant.name = super::defined_name(lowering, definition, &[subtype])?;
        scope.tokens.push(variant);
    }
    let kind = ActionKind::CreateTokensByChosenSubtype;
    scope.emitter.require(Capability::CreateTokenProposal);
    scope.emitter.require(Capability::CoreAction(kind));
    scope.emitter.push(Operation::ApplyAction {
        kind,
        inputs,
        continuation_slot: None,
        item_bound: MAXIMUM_BOUNDED_ITEMS,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, Operation, QueryKind};

    #[test]
    fn a_chosen_type_indexes_a_complete_and_ordered_family() {
        let source: crate::CardSource = serde_json::from_str(
            r#"{"oracle_id":"f2a6e26c-6bd6-4fca-ba9f-d52d01fc03ef","name":"Volrath's Laboratory","layout":"normal","mana_cost":"{5}","type_line":"Artifact","oracle_text":"As this artifact enters, choose a color and a creature type.\n{5}, {T}: Create a 2/2 creature token of the chosen color and type.","keywords":[]}"#,
        )
        .unwrap();
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node);
        let card = card.unwrap();
        let ability = &card.abilities[1];
        assert!(ability.spec.effects.is_empty());
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Query {
                kind: QueryKind::ObjectChosenColor,
                ..
            }
        )));
        let kind = ActionKind::CreateTokensByChosenSubtype;
        assert_eq!(ActionKind::from_tag(1305), Some(kind));
        assert_eq!(ActionKind::from_tag(u16::MAX), None);
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction { kind: action, inputs, .. }
                if *action == kind && inputs.len() == 4
        )));
        let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let mut catalog = crate::build_catalog(vec![card], &rules).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
        let family = &mut catalog.abilities[1].token_definitions;
        assert_eq!(
            family.len(),
            vizier_content_magic::CREATURE_SUBTYPES.lines().count()
        );
        family.swap(0, 1);
        assert!(vizier_content_magic::validate_catalog(&catalog, &rules).is_err());
        catalog.abilities[1].token_definitions.swap(0, 1);
        catalog.abilities[1].token_definitions.pop();
        assert!(vizier_content_magic::validate_catalog(&catalog, &rules).is_err());
    }
}
