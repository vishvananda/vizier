//! Spree and tiered are announced choices of distinct modes with one
//! mandatory additional mana cost per selected mode (rules 700.2, 702.172a
//! and 702.183a). Spree chooses one or more modes; tiered chooses one.
use super::super::group::{GroupKind, NodeGroup, NodePart};
use super::super::{mechanic::Parameters, mechanic_cast};
use super::{
    Frame, Lowered, Lowering, NodeAbility, NodeBody, NodeCapability, lower_frame, modal_body,
    shared_schedule,
};
use oracle_ir_grammar::model::ir;

/// The keyword that states how many of the costed modes are chosen.
#[derive(Clone, Copy)]
pub(super) enum Choice {
    Spree,
    Tiered,
}

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    choice: Choice,
    modes: &[ir::SpreeMode],
) -> Lowered<NodeAbility> {
    let Some(count) = u16::try_from(modes.len()).ok().filter(|n| *n >= 2) else {
        return Err(lowering.refuse("Ability", ability, NodeCapability::Slot("Spree mode count")));
    };
    let parts = lowering.each("modes", modes, |lowering, mode| {
        let cost = lowering.field("cost", |lowering| {
            let mana = mechanic_cast::declared_cost(
                lowering,
                ability,
                Parameters {
                    cost: Some(&mode.cost),
                    amount: None,
                    filter: None,
                },
            )?;
            if mana.symbols.contains(&crate::ManaSymbol::Variable) {
                return Err(lowering.refuse(
                    "Cost",
                    &mode.cost,
                    NodeCapability::Slot("fixed Spree cost"),
                ));
            }
            Ok(mana)
        });
        let body = lowering.field("ability", |lowering| spell(lowering, &mode.ability));
        Ok((cost?, body?))
    })?;
    let (costs, mut bodies): (Vec<_>, Vec<NodeBody>) = parts.into_iter().unzip();
    let (keyword, mechanic, maximum) = match choice {
        Choice::Spree => ("Spree", "modal.spree", count),
        Choice::Tiered => ("Tiered", "modal.tiered", 1),
    };
    let delayed = shared_schedule(lowering, "Ability", ability, &mut bodies)?;
    let spell = modal_body(1, maximum, false, bodies, costs);
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword,
        listed: false,
        declaration: None,
        parts: std::iter::once(NodePart::new(NodeAbility::Spell(spell), mechanic, mechanic))
            .chain(delayed.map(|part| *part))
            .collect(),
        catalog: None,
    })))
}

fn spell(lowering: &mut Lowering, ability: &ir::Ability) -> Lowered<NodeBody> {
    let ir::Ability::Spell { announcement, body } = ability else {
        return Err(lowering.refuse("Ability", ability, NodeCapability::Slot("Spree spell mode")));
    };
    let spell = lower_frame(lowering, Frame::Spell, true, false, announcement, body)?;
    // A mode has targets, a program and continuous contributions. A choice
    // or another declaration outside the program needs its own modal binding.
    if !spell.additional_costs.is_empty()
        || spell.mana_restriction.is_some()
        || spell.payment.is_some()
        || spell.object_choice.is_some()
        || spell.controller_sacrifice.is_some()
        || spell.preselected_library
        || spell.single_library_search
        || spell.revealed_hand_library
        || spell.optional_resolution
        || spell
            .scheduled
            .as_deref()
            .is_some_and(NodePart::is_created_watch)
    {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Slot("Spree mode metadata"),
        ));
    }
    Ok(spell)
}

#[cfg(test)]
mod tests {
    use crate::oracle_node::CompilePath;
    use crate::{ManaSymbol, ReminderPolicy, RulesTextRenderer};

    fn source(text: &str) -> crate::CardSource {
        serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000c172",
            "name":"Costed Options", "layout":"normal", "type_line":"Instant",
            "mana_cost":"{G}", "oracle_text":text, "keywords":["Spree"],
        }))
        .unwrap()
    }

    #[test]
    fn additional_costs_are_in_mode_order_with_independent_targets() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let text = "Spree\n+ {1}{G} — You gain 2 life.\n+ {0} — You gain 3 life.\n+ {2} — Destroy target artifact.";
        let (path, card) = compiler.compile_with_path(&source(text), &rules);
        assert_eq!(path, CompilePath::Node, "{card:?}");
        let card = card.unwrap();
        let [spell] = card.abilities.as_slice() else {
            panic!("one modal spell")
        };
        let choice = spell.spec.mode_choice.as_ref().unwrap();
        assert_eq!(
            (choice.minimum, choice.maximum, choice.allow_repetition),
            (1, 3, false)
        );
        let [first, second, last] = choice.extension.spree_costs.as_slice() else {
            panic!("one cost per mode")
        };
        assert_eq!(first.symbols.len(), 2);
        assert_eq!(first.symbols[0], ManaSymbol::Generic(1));
        assert_eq!(second.symbols, [ManaSymbol::Generic(0)]);
        assert_eq!(last.symbols, [ManaSymbol::Generic(2)]);
        assert_eq!(
            spell
                .modes
                .iter()
                .map(|mode| mode.targets.len())
                .collect::<Vec<_>>(),
            [0, 0, 1]
        );
        assert!(choice.modes.iter().all(|mode| mode.effects.is_empty()));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
        for bad in [
            text.replace("{1}{G}", "{X}"),
            text.replace("{2}", "{T}"),
            "Spree\n+ {2} — You gain 3 life.".to_owned(),
        ] {
            let (path, result) = compiler.compile_with_path(&source(&bad), &rules);
            assert!(path != CompilePath::Node || result.is_err(), "{bad}");
        }
    }
}

#[cfg(test)]
mod search_tests {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, Operation};

    #[test]
    fn spree_search_binds_selection_before_shuffle_and_top_placement() {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"ad3e705f-da57-4eff-84d7-2072522de988",
            "name":"Insatiable Avarice", "layout":"normal", "type_line":"Sorcery",
            "mana_cost":"{B}", "keywords":["Spree"],
            "oracle_text":"Spree (Choose one or more additional costs.)\n+ {2} — Search your library for a card, then shuffle and put that card on top.\n+ {B}{B} — Target player draws three cards and loses 3 life."
        })).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let ability = &catalog.abilities[0];
        let modes = &ability.mode_choice.as_ref().unwrap().modes;
        assert_eq!(modes.len(), 2);
        assert_eq!(modes[1].targets.len(), 1);
        let program = catalog.program(modes[0].program).unwrap();
        let actions: Vec<_> = program
            .operations
            .iter()
            .filter_map(|op| {
                if let Operation::ApplyAction {
                    kind,
                    inputs,
                    item_bound,
                    ..
                } = op
                {
                    Some((*kind, inputs, *item_bound))
                } else {
                    None
                }
            })
            .collect();
        let [
            (ActionKind::BindLibrarySelection, select, 1),
            (ActionKind::ShuffleLibrary, shuffle, 1),
            (ActionKind::ReorderLibraryObjects, reorder, 1),
        ] = actions.as_slice()
        else {
            panic!("unexpected search program: {program:?}");
        };
        assert_eq!(select[0], shuffle[0]);
        assert_eq!(shuffle[0], reorder[0]);
        assert_eq!(shuffle[1], reorder[1]);
        assert!(
            program
                .operations
                .iter()
                .any(|op| matches!(op, Operation::ConstBool { value: true, .. }))
        );
    }
}
