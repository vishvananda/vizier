use crate::{EffectDuration, EffectRecipient, EffectSpec, NumberExpr};
use vizier_rules::{ActionKind, Operation, ProposalKind};

pub(crate) fn temporary_targeted_spell_and_draw_compile_as_one_spell_effect() {
    crate::compiler_temporary_pump_treasure_tests::temporary_first_strike_pump_preserves_treasure_creation();
    let ruleset = crate::default_ruleset().expect("ruleset");
    for oracle_text in [
        "Target creature gains haste until end of turn.\nDraw a card.",
        "Target creature gains shadow until end of turn. (It can block or be blocked by only creatures with shadow.)\nDraw a card.",
        "Target creature gains swampwalk until end of turn. (It can't be blocked as long as defending player controls a Swamp.)\nDraw a card.",
        "Target creature gains trample until end of turn.\nDraw a card.",
        "Target creature gets +1/+0 and gains first strike until end of turn.\nDraw a card.",
        "Target creature gets +2/+1 and gains lifelink until end of turn.\nDraw a card.",
        "Target creature gets +2/+2 and gains trample until end of turn.\nDraw a card.",
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000d004",
            "name": "Generic Temporary Combat Cantrip",
            "layout": "normal",
            "mana_cost": "",
            "type_line": "Instant",
            "oracle_text": oracle_text,
        })
        .to_string();
        let card = crate::compile_json_line(&source, &ruleset)
            .unwrap_or_else(|error| panic!("{oracle_text}: {error:?}"));
        assert_eq!(card.abilities.len(), 1, "{oracle_text}");

        let spell = &card.abilities[0].spec;
        assert_eq!(
            spell.duration,
            Some(EffectDuration::UntilEndOfTurn),
            "{oracle_text}"
        );
        assert!(
            matches!(
                spell.effects.last(),
                Some(EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                    count: NumberExpr::Constant(1),
                    recipient: EffectRecipient::AbilityController,
                }))
            ),
            "{oracle_text}: {:?}",
            spell.effects
        );
        assert!(
            spell.effects.len() > 1,
            "{oracle_text}: {:?}",
            spell.effects
        );
        assert!(
            card.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::CreateContinuousEffect,
                        ..
                    }
                )),
            "{oracle_text}: {:?}",
            card.abilities[0].program.operations
        );
        assert!(
            card.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(
                    operation,
                    Operation::ProposeEvent {
                        kind: ProposalKind::Draw,
                        ..
                    }
                )),
            "{oracle_text}: {:?}",
            card.abilities[0].program.operations
        );
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&artifact).expect("load cantrip");
        assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), artifact);
        let catalog = &loaded.catalog;
        crate::catalog_ability_shapes(catalog).expect("typed ability decoding");
        let rendered = crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(
            rendered.is_complete(),
            "{oracle_text}: {:?}",
            rendered.errors
        );
        let rendered = rendered.plain_text(catalog).expect("rendered text");
        let first_clause = oracle_text
            .lines()
            .next()
            .unwrap()
            .split(" (")
            .next()
            .unwrap();
        assert_eq!(rendered, format!("{first_clause}\nDraw a card."));
    }
}
