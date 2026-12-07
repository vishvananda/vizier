use crate::{CardTypeChangeMode, GrantedKeyword, ManaColor, PermanentType, StaticOperation};

#[cfg(test)]
fn trample(operations: &[StaticOperation]) -> bool {
    matches!(
        operations,
        [
            StaticOperation::ChangeSelectedCardTypes { .. },
            StaticOperation::SetColorSet(_),
            StaticOperation::SetConstantBasePowerToughness { .. },
            StaticOperation::GrantSelectedKeyword(GrantedKeyword::Trample),
        ]
    )
}

fn color_words(mask: u8) -> Option<ManaColor> {
    match mask {
        1 => Some(ManaColor::White),
        2 => Some(ManaColor::Blue),
        4 => Some(ManaColor::Black),
        8 => Some(ManaColor::Red),
        16 => Some(ManaColor::Green),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn distinguishes_land_animation_with_and_without_trample() {
        let plain = [
            StaticOperation::ChangeSelectedCardTypes {
                card_types: [Some(PermanentType::Creature), None, None, None],
                subtype: Some("Ooze"),
                type_change: CardTypeChangeMode::RetainExisting,
            },
            StaticOperation::SetColorSet(4),
            StaticOperation::SetConstantBasePowerToughness {
                power: 3,
                toughness: 3,
            },
        ];
        assert!(!trample(&plain));
        let mut with_trample = plain.to_vec();
        with_trample.push(StaticOperation::GrantSelectedKeyword(
            GrantedKeyword::Trample,
        ));
        assert!(trample(&with_trample));
        assert_eq!(color_words(4), Some(ManaColor::Black));
        assert_eq!(color_words(128), None);
    }
}
