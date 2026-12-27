//! An unrepresentable repeated object cost is invalid, never an absent cost.
use super::*;
use crate::game::test_support::{engine_with_card_source_and_opening, object_in};
use crate::state::{StackChoices, ZoneKind};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn overflowing_exile_totals_cannot_be_quoted_as_free_costs() {
    const ID: &str = "00000000-0000-4000-8000-000000157100";
    let cards = serde_json::json!({"oracle_id":ID,"name":"Generic Bounded Squad Cost","layout":"normal","type_line":"Creature","power":"1","toughness":"2","mana_cost":"{0}","oracle_text":"Squad—Exile 100 cards from your graveyard.","keywords":["Squad"]}).to_string();
    let engine =
        engine_with_card_source_and_opening(MatchId([96; 16]), &cards, &[ID; 12], &[ID; 12], 6);
    let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, ID);
    let subject = InFlightSubject::Cast(object);
    let ability = available(&engine, subject)[0];
    let base = vec![crate::cardpack::CostPaymentOption {
        requirements: Vec::new(),
        life: 0,
        phyrexian: 0,
    }];
    let mut choices = StackChoices::default();
    // Both election counts fit the ordinary repetition bound. Only the total
    // object count distinguishes the representable cost from the overflow.
    choices.extras_mut().replicate_payments.insert(ability, 655);
    assert_eq!(
        subject_exile_count(&engine, subject, &choices),
        Some(65_500)
    );
    assert!(add_costs(&engine, subject, &choices, base.clone()).is_some());
    choices.extras_mut().replicate_payments.insert(ability, 656);
    assert!(subject_exile_count(&engine, subject, &choices).is_none());
    assert!(add_costs(&engine, subject, &choices, base).is_none());
}
