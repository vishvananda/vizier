use super::ManaAbilityActivation;
use super::test_support::setup_battlefield;
use crate::state::{
    CHOSEN_COLOR_DESIGNATION, Color, DesignationOccurrenceId, DesignationState, Duration, ManaKind,
    RuleTag, RulesSource, Timestamp, TypedValue,
};
use vizier_core::MatchId;

pub(crate) fn fixed_and_recorded_choices_offer_only_current_source_outputs() {
    const ID: &str = "00000000-0000-4000-8000-000000002021";
    for (symbol, fixed) in [
        ("W", ManaKind::White),
        ("U", ManaKind::Blue),
        ("B", ManaKind::Black),
        ("R", ManaKind::Red),
        ("G", ManaKind::Green),
        ("C", ManaKind::Colorless),
    ] {
        let source = serde_json::json!({
            "oracle_id": ID, "name": "Generic Output Source", "layout": "normal",
            "type_line": "Artifact", "oracle_text": format!("As this artifact enters, choose a color.\n{{T}}: Add {{{symbol}}} or one mana of the chosen color."),
        });
        let (mut engine, _, _, objects, _) = setup_battlefield(
            MatchId(*b"recorded-choice-"),
            &format!("{}\n{source}", super::test_support::CARDS),
            &[ID, ID],
            &[],
        );
        for color in [None].into_iter().chain(Color::ALL.into_iter().map(Some)) {
            let state = engine.state.objects_mut().get_mut(objects[0]).unwrap();
            state.designations.clear();
            if let Some(color) = color {
                state.designations.push(DesignationState {
                    id: DesignationOccurrenceId(1),
                    kind: CHOSEN_COLOR_DESIGNATION,
                    slot: 0,
                    value: TypedValue::Color(color),
                    source: RulesSource::Rule(RuleTag(1)),
                    created_at: Timestamp(0),
                    duration: Duration::Permanent,
                });
            }
            let chosen = color.map(|color| match color {
                Color::White => ManaKind::White,
                Color::Blue => ManaKind::Blue,
                Color::Black => ManaKind::Black,
                Color::Red => ManaKind::Red,
                Color::Green => ManaKind::Green,
            });
            let options = engine
                .effective_mana_ability_kind_choices(objects[0], 1)
                .unwrap();
            assert_eq!(
                options.len(),
                if chosen.is_some_and(|color| color != fixed) {
                    2
                } else {
                    1
                }
            );
            for kind in [
                ManaKind::White,
                ManaKind::Blue,
                ManaKind::Black,
                ManaKind::Red,
                ManaKind::Green,
                ManaKind::Colorless,
            ] {
                let allowed = kind == fixed || chosen == Some(kind);
                assert_eq!(options.contains(&kind.into()), allowed);
                let units = engine
                    .checked_mana_units(ManaAbilityActivation {
                        source: objects[0],
                        ability_ordinal: 1,
                        mana_kind: Some(kind.into()),
                        sacrifice: None,
                        counters_removed: None,
                    })
                    .unwrap();
                assert_eq!(units.len(), usize::from(allowed));
                if allowed {
                    assert_eq!(units[0].kind, kind);
                }
            }
            assert_eq!(
                engine.effective_mana_ability_kind_choices(objects[1], 1),
                Ok(vec![fixed.into()])
            );
        }
    }
}
