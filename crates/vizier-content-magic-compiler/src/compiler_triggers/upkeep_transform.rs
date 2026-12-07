//! Original werewolf transformation is an intervening-if trigger, independent
//! of the day/night designation and of which player took the preceding turn.
use crate::{
    AbilityAst, EffectRecipient, EffectSpec, SourceTapCondition, TriggerConditionSpec,
    TriggerControllerScope, TriggerStep, TriggerSubject,
};

pub(crate) fn previous_turn_spells(
    condition: TriggerConditionSpec,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::Any,
        SourceTapCondition::Any,
    );
    trigger.subject = TriggerSubject::Source;
    trigger.intervening_condition = Some(condition);
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::Transform {
                recipient: EffectRecipient::Source,
            }],
        ),
        "trigger.upkeep_previous_turn_spells_transform",
        "trigger.upkeep_previous_turn_spells_transform",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        ReminderPolicy, RulesTextRenderer, TriggerConditionDefinition, build_catalog,
        compile_json_line, default_ruleset, ruleset_for_cards,
    };

    pub(crate) fn both_faces_compile_render_and_catalog_round_trip() {
        let rules = default_ruleset().unwrap();
        let source = include_str!("../../../../fixtures/cards/foundation-upkeep-transform.jsonl");
        let card = compile_json_line(source.trim(), &rules).unwrap();
        let catalog = build_catalog(
            vec![card.clone()],
            &ruleset_for_cards(&rules, &[card]).unwrap(),
        )
        .unwrap();
        let conditions = catalog
            .abilities
            .iter()
            .map(|ability| {
                ability
                    .trigger
                    .as_ref()
                    .unwrap()
                    .intervening_condition
                    .clone()
                    .unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(
            conditions,
            [
                TriggerConditionDefinition::NoSpellsCastLastTurn,
                TriggerConditionDefinition::PlayerCastTwoOrMoreSpellsLastTurn
            ]
        );
        let evidence =
            crate::draft_evidence(&[compile_json_line(source.trim(), &rules).unwrap()]).unwrap();
        let artifact = crate::compile_cardpack_artifact(source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&artifact).unwrap();
        assert_eq!(catalog.canonical_hash(), loaded.catalog.canonical_hash());
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), artifact);
        for (face, clause) in catalog.cards[0].faces.iter().zip([
            "At the beginning of each upkeep, if no spells were cast last turn, transform this creature.",
            "At the beginning of each upkeep, if a player cast two or more spells last turn, transform this creature.",
        ]) {
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_face(catalog.cards[0].id, *face);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), clause);
        }
    }
}
