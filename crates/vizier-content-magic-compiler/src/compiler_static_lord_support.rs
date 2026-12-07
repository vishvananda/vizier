use crate::{AbilityAst, EffectSpec, StaticObjectRelation, StaticPermanentSelector};
use crate::{ReminderPolicy, RulesTextRenderer};

pub(super) fn assert_tribal_lord_compiles(
    oracle_id: &str,
    name: &str,
    type_line: &str,
    oracle_text: &str,
    subtype: &str,
    keyword: crate::GrantedKeyword,
) {
    let source = format!(
        r#"{{"oracle_id":"{oracle_id}","name":"{name}","layout":"normal","mana_cost":"{{1}}","type_line":"{type_line}","oracle_text":"{oracle_text}","power":"2","toughness":"2"}}"#
    );
    let compiled =
        crate::compile_oracle_fixture(&source, &crate::default_ruleset().expect("ruleset"))
            .expect("subtype lord compiles");
    assert_eq!(compiled.abilities.len(), 1);
    assert!(
        matches!(
            compiled.abilities[0].ast,
            AbilityAst::StaticEffects { ref effects, .. }
                if matches!(effects.as_slice(), [EffectSpec::StaticPowerToughness {
                    power: 1,
                    toughness: 1,
                    selector: StaticPermanentSelector {
                        subtypes,
                        object_relation: StaticObjectRelation::OtherThanSource,
                        ..
                    },
                    keyword: Some(actual_keyword),
                }] if subtypes.len() == 1 && subtypes[0] == subtype && *actual_keyword == keyword)
        ),
        "unexpected typed ability: {:#?}",
        compiled.abilities[0].ast
    );
    let linked = crate::ruleset_for_cards(
        &crate::default_ruleset().expect("ruleset"),
        std::slice::from_ref(&compiled),
    )
    .expect("lord ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("lord catalog");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::Standard).render_card(catalog.cards[0].id);
    assert_eq!(
        rendered.plain_text(&catalog).expect("lord rules text"),
        oracle_text
    );
}
