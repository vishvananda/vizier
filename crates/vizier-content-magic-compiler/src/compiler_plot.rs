//! Plot lowers hand special actions and effect-created permissions.
use crate::{AbilityAst, AbilitySpec, AbilityZone, ActivationTiming, EffectSpec, LibraryTopAction};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(crate) fn plot_nonland_rest_to_hand(count: u16) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![EffectSpec::LibraryTop(
                LibraryTopAction::PlotNonlandRestToHand { count },
            )],
            None,
        ),
        "spell.look_plot_nonland_rest_hand",
        "casting.plot_library",
    )
}

pub(crate) fn plotted_damage(
    spell: crate::SpellEffectSpec,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let mut ast =
        crate::compiler_triggers::source_death_trigger_ast(spell.effects.first()?.clone());
    let AbilityAst::TriggeredEffects {
        trigger,
        active_zones,
        targets,
        effects,
        ..
    } = &mut ast
    else {
        return None;
    };
    trigger.event = crate::TriggerEventKind::BecomesPlotted;
    trigger.from_zone = None;
    trigger.to_zone = None;
    *active_zones = vec![AbilityZone::Exile];
    *targets = spell.targets;
    *effects = spell.effects;
    Some((
        ast,
        "trigger.source_becomes_plotted_damage",
        "trigger.plotted_damage",
    ))
}

pub(crate) fn plot(cost: crate::ManaCostExpr) -> (AbilityAst, &'static str, &'static str) {
    let mut activation = crate::ability_spec::ordinary_activation(cost, false);
    activation.active_zones = Some(vec![AbilityZone::Hand]);
    activation.timing = ActivationTiming::Sorcery;
    (
        crate::ability_spec::activated_effects(
            activation,
            Vec::new(),
            vec![EffectSpec::PlotSource],
            None,
        ),
        "keyword.plot_mana",
        "casting.plot",
    )
}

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

/// Plot is represented by its lowered action, rather than a permanent keyword.
pub(super) fn remove_lowered_keyword(
    card: &mut crate::source::NormalizedCard,
    coverage: &crate::CardCoverage,
) {
    if coverage
        .mechanic_ids
        .iter()
        .any(|id| id.starts_with("casting.plot"))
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
                let reminded =
                    crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::Standard)
                        .render_card(loaded.catalog.cards[0].id)
                        .plain_text(&loaded.catalog)
                        .expect("reminder render");
                assert!(
                    reminded.contains("You may pay {0} and exile this card"),
                    "{reminded}"
                );
            }
        }
    }
}
