//! Shared admission for mode-local chosen-X target counts.
use crate::{PermanentType, TargetChooser, TargetCountBinding, TargetSpec, TargetSpecPredicate};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shape {
    NoX,
    Uniform,
    Mixed,
    Unsupported,
}

pub(crate) fn classify(modes: &[&[TargetSpec]], choose_one: bool) -> Shape {
    let has_x = modes
        .iter()
        .flat_map(|targets| targets.iter())
        .any(|target| target.count_binding == TargetCountBinding::ExactlyChosenX);
    if !has_x {
        return Shape::NoX;
    }
    if !choose_one {
        return Shape::Unsupported;
    }
    if modes.iter().all(|targets| {
        matches!(*targets, [target] if target.count_binding == TargetCountBinding::ExactlyChosenX)
    }) {
        return Shape::Uniform;
    }
    let x_group = |targets: &[TargetSpec]| {
        matches!(targets, [target]
            if target.count_binding == TargetCountBinding::ExactlyChosenX
                && target.minimum == 0 && target.maximum > 0 && target.distinct
                && target.chooser == TargetChooser::AbilityController
                && matches!(&target.predicate, TargetSpecPredicate::PermanentTypes(types)
                    if types.len() == 2 && types.contains(&PermanentType::Artifact)
                        && types.contains(&PermanentType::Enchantment)))
    };
    let player = |targets: &[TargetSpec]| {
        matches!(targets, [target]
            if target.count_binding == TargetCountBinding::Fixed
                && (target.minimum, target.maximum) == (1, 1)
                && target.chooser == TargetChooser::AbilityController
                && target.predicate == TargetSpecPredicate::Player)
    };
    if let [first, second] = modes
        && ((x_group(first) && player(second)) || (player(first) && x_group(second)))
    {
        Shape::Mixed
    } else {
        Shape::Unsupported
    }
}

pub(crate) fn ability_shape(ability: &crate::CompiledAbility) -> Shape {
    let Some(choice) = &ability.spec.mode_choice else {
        return Shape::NoX;
    };
    let groups: Vec<&[TargetSpec]> = ability
        .modes
        .iter()
        .map(|mode| mode.targets.as_slice())
        .collect();
    let shape = classify(
        &groups,
        (choice.minimum, choice.maximum, choice.allow_repetition) == (1, 1, false),
    );
    if shape != Shape::Mixed {
        return shape;
    }
    let ext = &choice.extension;
    if ext.chooser != vizier_content_magic::ModeChooser::Controller
        || ext.branch.is_some()
        || ext.choose_on_resolution
        || ext.unchosen.is_some()
        || ext.commander_both
        || ext.distinct_players
        || ext.maximum_condition.is_some()
        || !ext.spree_costs.is_empty()
        || !ext.weights.is_empty()
        || ext.awaken.is_some()
        || ext.cleave.is_some()
        || ext.overload.is_some()
        || ext.entwine.is_some()
        || ext.escalate.is_some()
        || !ext.object_choices.is_empty()
        || !ext.tokens.is_empty()
    {
        Shape::Unsupported
    } else {
        Shape::Mixed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn x() -> TargetSpec {
        TargetSpec {
            count_binding: TargetCountBinding::ExactlyChosenX,
            minimum: 0,
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            predicate: TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Artifact,
                PermanentType::Enchantment,
            ]),
            distinct: true,
            chooser: TargetChooser::AbilityController,
        }
    }
    fn player() -> TargetSpec {
        TargetSpec {
            count_binding: TargetCountBinding::Fixed,
            minimum: 1,
            maximum: 1,
            predicate: TargetSpecPredicate::Player,
            distinct: true,
            chooser: TargetChooser::AbilityController,
        }
    }
    #[test]
    fn mixed_shape_and_zero_capacity_bound() {
        let x = [x()];
        let p = [player()];
        assert_eq!(classify(&[&x, &p], true), Shape::Mixed);
        assert_eq!(classify(&[&p, &x], true), Shape::Mixed);
        assert_eq!(classify(&[&x, &p], false), Shape::Unsupported);
        let mut zero = x[0].clone();
        zero.maximum = 0;
        assert_eq!(classify(&[&[zero], &p], true), Shape::Unsupported);
    }
    #[test]
    fn other_shapes_remain_refused_and_uniform_is_preserved() {
        let x = x();
        let p = player();
        assert_eq!(
            classify(&[std::slice::from_ref(&x), std::slice::from_ref(&x)], true),
            Shape::Uniform
        );
        assert_eq!(classify(&[std::slice::from_ref(&p)], false), Shape::NoX);
        let mut bad = x.clone();
        bad.distinct = false;
        assert_eq!(
            classify(&[&[bad], std::slice::from_ref(&p)], true),
            Shape::Unsupported
        );
        let mut bad = x.clone();
        bad.predicate = TargetSpecPredicate::Permanent;
        assert_eq!(
            classify(&[&[bad], std::slice::from_ref(&p)], true),
            Shape::Unsupported
        );
        assert_eq!(
            classify(&[&[x.clone(), p.clone()], std::slice::from_ref(&p)], true),
            Shape::Unsupported
        );
        assert_eq!(
            classify(
                &[&[x], std::slice::from_ref(&p), std::slice::from_ref(&p)],
                true
            ),
            Shape::Unsupported
        );
    }
}
