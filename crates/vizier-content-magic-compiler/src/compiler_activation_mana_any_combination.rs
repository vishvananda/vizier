use crate::{AbilityAst, EffectSpec, ManaColor, ModeChoiceExtension, ModeChoiceSpec, ModeSpec};

pub(crate) fn tap_for_colors(
    amount: u32,
    restriction: Option<crate::ManaSpendRestrictionSpec>,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let modes = combinations(amount)?;
    let effects = modes.modes.first()?.effects.clone();
    let mut activation = crate::ability_spec::activation(None, true, false, true, Vec::new());
    activation.mana_spend_restrictions.extend(restriction);
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: Vec::new(),
            mode_choice: Some(modes),
            effects,
            duration: None,
        },
        "activated.add_mana_combination",
        "mana.add_combination",
    ))
}

fn combinations(amount: u32) -> Option<ModeChoiceSpec> {
    (amount > 1).then_some(())?;
    let distributions = (1..=4).try_fold(1_u64, |count, step| {
        count
            .checked_mul(u64::from(amount) + step)
            .map(|value| value / step)
    })?;
    (distributions <= u64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).then_some(())?;
    let colors = [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ];
    let mut modes = Vec::new();
    let mut counts = [0; 5];
    compositions(colors, 0, amount, &mut counts, &mut modes);
    let count = u16::try_from(modes.len()).ok()?;
    (count <= vizier_rules::MAXIMUM_BOUNDED_ITEMS).then_some(())?;
    Some(ModeChoiceSpec {
        allow_repetition: false,
        extension: ModeChoiceExtension {
            choose_on_resolution: false,
            commander_both: false,
            spree_costs: Vec::new(),
            awaken: None,
            cleave: None,
            overload: None,
            escalate: None,
            entwine: None,
        },
        minimum: 1,
        maximum: 1,
        modes,
    })
}

fn compositions(
    colors: [ManaColor; 5],
    index: usize,
    remaining: u32,
    counts: &mut [u32; 5],
    modes: &mut Vec<ModeSpec>,
) {
    if index == colors.len() - 1 {
        counts[index] = remaining;
        let output = counts
            .iter()
            .enumerate()
            .flat_map(|(color, amount)| {
                std::iter::repeat_n(colors[color], usize::try_from(*amount).expect("mana count"))
            })
            .collect::<Vec<_>>();
        let effects = vec![EffectSpec::Primitive(
            crate::EffectPrimitive::ProduceResources {
                choices: vec![output],
                recipient: crate::ResourceRecipient::ActivatingPlayer,
                stored_kind: None,
                dynamic_count: None,
                validation: false,
            },
        )];
        modes.push(ModeSpec {
            targets: Vec::new(),
            effects,
            duration: None,
        });
        return;
    }
    for count in (0..=remaining).rev() {
        counts[index] = count;
        compositions(colors, index + 1, remaining - count, counts, modes);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn five_mana_any_combination_enumerates_every_color_distribution() {
        let choice = super::combinations(5).expect("all five-color combinations");
        assert_eq!(choice.modes.len(), 126);
        assert!(choice.modes.iter().all(|mode| {
            mode.effects
                .iter()
                .map(|effect| match effect {
                    crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
                        choices,
                        ..
                    }) => choices.first().map_or(0, Vec::len),
                    _ => 0,
                })
                .sum::<usize>()
                == 5
        }));
    }
    pub(crate) fn combinations_are_bounded_before_enumeration_and_round_trip_other_quantities() {
        assert!(super::combinations(11).is_none());
        assert!(super::combinations(u32::MAX).is_none());
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000af04", "name": "Generic Color Combination",
            "layout": "normal", "type_line": "Artifact", "oracle_text": "{T}: Add three mana in any combination of colors.",
        }).to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
    }
}
