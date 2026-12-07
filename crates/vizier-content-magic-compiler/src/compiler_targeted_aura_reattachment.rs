use crate::ability_spec::{one, spell_effects};
use crate::{
    AbilityAst, ActivationSpec, AdditionalCostSpec, EffectSpec, PermanentType,
    ResolutionObjectChoiceSpec, TargetSpec, TargetSpecPredicate, TriggerPlayer,
};

type Lowered = (AbilityAst, &'static str, &'static str);

fn target_and_choice(types: Vec<PermanentType>) -> (Vec<TargetSpec>, ResolutionObjectChoiceSpec) {
    let target = one(TargetSpecPredicate::PermanentAttachedToTypes {
        required_subtypes: vec!["Aura".to_owned()],
        attached_to_types: types.clone(),
    });
    let choice = ResolutionObjectChoiceSpec {
        predicate: TargetSpecPredicate::PermanentTypes(types),
        source_player: TriggerPlayer::AbilityController,
        chooser: TriggerPlayer::AbilityController,
        minimum: 1,
        maximum: 1,
        reveal: false,
    };
    (vec![target], choice)
}

pub(crate) fn activated(
    mut activation: ActivationSpec,
    additional_costs: Vec<AdditionalCostSpec>,
) -> Lowered {
    let (targets, choice) = target_and_choice(vec![PermanentType::Creature]);
    activation.resolution_object_choice = Some(Box::new(choice));
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets,
            mode_choice: None,
            effects: vec![EffectSpec::AttachTargetToTarget],
            duration: None,
        },
        "activated.attach_target_to_target",
        "attachment.attach_target_to_target",
    )
}

pub(crate) fn spell() -> Lowered {
    let (targets, choice) = target_and_choice(vec![PermanentType::Creature, PermanentType::Land]);
    let mut ast = spell_effects(targets, vec![EffectSpec::AttachTargetToTarget], None);
    let AbilityAst::SpellEffects(spec) = &mut ast else {
        unreachable!("spell effects builder")
    };
    spec.resolution_object_choice = Some(Box::new(choice));
    (
        ast,
        "spell.attach_target_aura_to_same_type",
        "attachment.attach_target_to_target",
    )
}
