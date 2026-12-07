use crate::{AbilityAst, EffectRecipient, EffectSpec, GrantedKeyword, StaticPermanentEffect};

pub(crate) fn grant(
    selector: crate::StaticPermanentSelector,
    power: i64,
    toughness: i64,
    keywords: Vec<GrantedKeyword>,
    subtype: &str,
    (granted, granted_syntax, granted_mechanic): (AbilityAst, &'static str, &'static str),
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let mut effects = vec![StaticPermanentEffect::ModifyPowerToughness { power, toughness }];
    effects.extend(
        keywords
            .into_iter()
            .map(StaticPermanentEffect::GrantKeyword),
    );
    effects.push(StaticPermanentEffect::ChangeCardTypes {
        card_types: Vec::new(),
        subtype: Some(subtype.to_owned()),
        type_change: crate::CardTypeChangeMode::RetainExisting,
    });
    let mut ability =
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector,
            effects,
        });
    let AbilityAst::StaticEffects { effects, .. } = &mut ability else {
        return None;
    };
    effects.push(EffectSpec::GiveAbility {
        recipient: EffectRecipient::AttachedObject,
        granted: Box::new(granted),
        granted_syntax,
        granted_mechanic,
        granted_ability_ordinal: 0,
    });
    Some((
        ability,
        "static.attached_granted_characteristics",
        "continuous.attached_granted_characteristics",
    ))
}
