//! Plot lowers hand special actions and effect-created permissions.
use crate::{AbilitySpec, EffectSpec, LibraryTopAction};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ResolveInstead, SpellChange, ValueType,
};

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let player = Register::new(0, ValueType::Player);
    let value = Register::new(1, ValueType::Int);
    let target = Register::new(1, ValueType::Target);
    let (kind, parameters, mut operations, inputs, slot, bound) = match spec.effects.as_slice() {
        [EffectSpec::PlotSource] => (
            ActionKind::PlotCard,
            vec![player, target],
            Vec::new(),
            vec![target, player],
            None,
            1,
        ),
        [EffectSpec::LibraryTop(LibraryTopAction::PlotNonlandRestToHand { count })]
            if *count > 0 && *count <= 32 =>
        {
            (
                ActionKind::PlotLibraryTop,
                vec![player],
                vec![Operation::ConstInt {
                    out: value,
                    value: i64::from(*count),
                }],
                vec![player, value],
                Some(0),
                *count,
            )
        }
        _ => return None,
    };
    operations.push(Operation::ApplyAction {
        kind,
        inputs,
        continuation_slot: slot,
        item_bound: bound,
    });
    operations.push(Operation::Return);
    let mut capabilities =
        BTreeSet::from([Capability::CoreAction(kind), Capability::ZoneMoveProposal]);
    if slot.is_some() {
        capabilities.insert(Capability::PlayerDecision);
    }
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations,
    })
}

/// An effect can plot a card directly without a plot cost on the spell: a
/// card of the library, a card in exile, or a resolved spell.
pub(super) fn plots_a_card(ability: &crate::CompiledAbility) -> bool {
    // An effect after "if you do" stands in a branch of its program.
    vizier_content_magic::any_operation(&ability.program.operations, &|op| {
        matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::PlotLibraryTop | ActionKind::PlotExiledCards,
                ..
            }
        ) || matches!(op, Operation::ChangeSpell { changes, .. }
            if changes.contains(&SpellChange::ResolvesInstead(ResolveInstead::Plotted)))
    })
}

/// The action supplies the Plot metadata.
pub(super) fn remove_lowered_keyword(
    card: &mut crate::source::NormalizedCard,
    abilities: &[crate::CompiledAbility],
) {
    if abilities
        .iter()
        .any(|ability| ability.mechanic_id == "casting.plot" || plots_a_card(ability))
    {
        card.keywords.retain(|keyword| keyword != "Plot");
    }
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn plot_oracle_roundtrips_cost_trigger_and_library_effect() {
        let base = crate::default_ruleset().expect("ruleset");
        for (type_line, text, keywords) in [
            (
                "Creature — Beast",
                "Flying\nPlot {3}{U}",
                vec!["Flying", "Plot"],
            ),
            (
                "Creature — Beast",
                "When this card becomes plotted, it deals 2 damage to any target.\nPlot {0}",
                vec!["Plot"],
            ),
            (
                "Sorcery",
                "Look at the top three cards of your library. You may exile a nonland card from among them. If you do, it becomes plotted. Put the rest into your hand.",
                vec!["Plot"],
            ),
        ] {
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007170", "name":"Generic Plot Subject", "layout":"normal", "mana_cost":"{4}{U}", "type_line":type_line, "power":"4", "toughness":"3", "oracle_text":text, "keywords":keywords}).to_string();
            let compiled =
                crate::compile_oracle_fixture(&source, &base).expect("plot Oracle compiles");
            let evidence =
                crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
            let artifact =
                crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
            let loaded = crate::load_cardpack(&artifact).expect("decode");
            let rendered =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id)
                    .plain_text(&loaded.catalog)
                    .expect("render");
            assert_eq!(rendered, text);
            if text.ends_with("Plot {0}") {
                // Source templates omit reminder text. Also check the
                // zero-cost reminder for a catalog without that template.
                let mut card = compiled;
                let plot = card
                    .abilities
                    .iter_mut()
                    .find(|ability| ability.mechanic_id == "casting.plot")
                    .expect("plot action");
                assert!(plot.display.take().is_some());
                let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
                let catalog = crate::build_catalog(vec![card], &linked).unwrap();
                let reminded =
                    crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::Standard)
                        .render_card(catalog.cards[0].id)
                        .plain_text(&catalog)
                        .expect("reminder render");
                assert!(
                    reminded.contains("You may pay {0} and exile this card"),
                    "{reminded}"
                );
            }
        }
    }
}
