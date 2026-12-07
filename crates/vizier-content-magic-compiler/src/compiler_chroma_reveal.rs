//! A resolution-selected reveal followed by one symbol-scaled life proposal.
use crate::{
    AbilityAst, AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, NumberQuery,
};

pub(crate) fn reveal_and_gain(color: crate::ManaColor, per_symbol: i64) -> Option<AbilityAst> {
    let mut ast = crate::ability_spec::spell_effects(
        vec![],
        vec![
            EffectSpec::Primitive(EffectPrimitive::Reveal),
            EffectSpec::Primitive(EffectPrimitive::LifeGain {
                amount: NumberExpr::Extension(NumberQuery::SelectedManaSymbols {
                    color,
                    per_symbol,
                }),
                recipient: EffectRecipient::AbilityController,
            }),
        ],
        None,
    );
    let AbilityAst::SpellEffects(spell) = &mut ast else {
        return None;
    };
    spell.resolution_object_choice = Some(Box::new(crate::ResolutionObjectChoiceSpec {
        predicate: crate::TargetSpecPredicate::ZoneCards {
            zone: crate::AbilityZone::Hand,
            card_types: vec![],
            required_supertypes: vec![],
            required_subtypes: vec![],
        },
        source_player: crate::TriggerPlayer::AbilityController,
        chooser: crate::TriggerPlayer::AbilityController,
        minimum: 0,
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        reveal: true,
    }));
    Some(ast)
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    let [
        EffectSpec::Primitive(EffectPrimitive::Reveal),
        EffectSpec::Primitive(EffectPrimitive::LifeGain {
            amount: NumberExpr::Extension(NumberQuery::SelectedManaSymbols { color, per_symbol }),
            recipient: EffectRecipient::AbilityController,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(vizier_content_magic::chroma_reveal::program(
        *color,
        *per_symbol,
    ))
}
