use crate::{CharacteristicCount, EffectPrimitive, EffectSpec};
use crate::{GrantedKeyword, StaticPermanentEffect};
use vizier_content_text::effect::CountBasis;

fn compile(oracle_text: &str, index: u32) -> crate::CompiledCard {
    let source = serde_json::json!({
        "oracle_id": format!("00000000-0000-4000-8000-{index:012}"),
        "name": format!("Generic Aura Packet {index}"),
        "layout": "normal",
        "mana_cost": "{1}",
        "type_line": "Enchantment — Aura",
        "oracle_text": oracle_text,
        "keywords": ["Enchant"],
    });
    crate::compile_json_line(&source.to_string(), &crate::default_ruleset().unwrap())
        .unwrap_or_else(|error| panic!("{oracle_text}: {error:?}"))
}

pub(crate) fn attached_creature_count_and_conditional_human_first_strike_compile_typed() {
    let card = compile(
        "Enchant creature\nEnchanted creature gets +1/+1 for each creature you control.\nAs long as enchanted creature is a Human, it has first strike.",
        541,
    );
    assert!(card.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::Primitive(
            EffectPrimitive::ScaleCharacteristics {
                count: CountBasis::Measure(CharacteristicCount::SourceControllerCreatures),
                ..
            }
        )]
    )));
    assert!(card.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::StaticSelectedPermanentEffects { selector, effects }]
            if effects == &[StaticPermanentEffect::GrantKeyword(GrantedKeyword::FirstStrike)]
            && selector.attached_to_source()
            && selector.subtypes == ["Human"]
    )));
}

pub(crate) fn attached_keyword_loss_and_control_compile_to_existing_static_effects() {
    let mammoth = compile("Enchant creature\nEnchanted creature loses flying.", 542);
    assert!(mammoth.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::StaticSelectedPermanentEffects { effects, .. }]
            if effects == &[StaticPermanentEffect::RemoveKeyword(GrantedKeyword::Flying)]
    )));

    let pilot = compile("Enchant creature\nYou control enchanted creature.", 543);
    assert!(pilot.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::StaticControl { selector }] if selector.attached_to_source()
    )));
}

pub(crate) fn shimmerwilds_growth_oracle_compiles_as_an_attached_chosen_color_mana_trigger() {
    let card = compile(
        "Enchant land\nAs this Aura enters, choose a color.\nEnchanted land is the chosen color.\nWhenever enchanted land is tapped for mana, its controller adds an additional one mana of the chosen color.",
        544,
    );
    assert!(card.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::StaticSelectedPermanentEffects { selector, effects }]
            if selector.attached_to_source()
                && selector.permanent_types == [crate::PermanentType::Land]
                && effects == &[StaticPermanentEffect::SetSourceChosenColor]
    )));
    assert!(card.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::TriggerPlayerChange {
            effect: crate::TriggerEffect::AddManaOfSourceChosenColor {
                player: crate::TriggerPlayer::ActivePlayer,
                amount: 1,
            }
        }]
    )));
}
