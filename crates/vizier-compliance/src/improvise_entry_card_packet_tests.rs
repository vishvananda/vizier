//! Recipient impact: these eight cards compose existing Oracle keyword,
//! morbid trigger, token creation, temporary self-pump and counter-payment
//! shapes. The canonical morbid renderer now delegates non-Clue token bodies
//! to the ordinary typed token renderer. No representation or visibility changes.
//! Owners: Oracle compiler; `token_creation` and action evaluators; existing
//! combat, mana payment, death-history and temporary-effect owners.
//! The set cases below cover both entry outcomes, flying blocks, repeated
//! pumps and cleanup, token counts/types, haste/trample and paid/declined
//! counter continuations. The shared negative cases cover morbid without a
//! death. `compare_cases` checks native replay against
//! serialized recipient actions at every affected boundary for both players.
//! Unified integration admission remains unverified by this local packet.
use crate::player_view_retained_cost_tests::compare_cases;

pub(crate) fn morbid_entry_and_flying_agree_through_player_view() {
    compare_cases(&[
        ("sets/SOI/emissary-of-the-sleepless", 0),
        ("foundation/05-effects/morbid-entry-no-death", 0),
        ("foundation/05-effects/morbid-entry-prior-turn", 0),
    ]);
}

pub(crate) fn improvise_pump_trample_and_counter_payments_agree_through_player_view() {
    compare_cases(&[
        ("sets/AER/freejam-regent", 0),
        ("sets/AER/enraged-giant", 0),
        ("sets/AER/metallic-rebuke", 0),
    ]);
}

pub(crate) fn entry_tokens_and_haste_agree_through_player_view() {
    compare_cases(&[
        ("sets/TLA/treetop-freedom-fighters", 0),
        ("sets/ONE/chimney-rabble", 0),
        ("sets/TMT/mechanized-ninja-cavalry", 0),
        ("sets/BLB/head-of-the-homestead", 0),
    ]);
}

pub(crate) fn linked_schedule_producers_agree_through_player_view() {
    crate::improvise_entry_card_packet_tests::morbid_entry_and_flying_agree_through_player_view();
    crate::improvise_entry_card_packet_tests::entry_tokens_and_haste_agree_through_player_view();
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/05-effects/source-death-schedules-token", 0),
        ("foundation/07-turn/next-upkeep-draw-from-entry", 0),
        ("sets/ARN/rukh-egg", 0),
        ("sets/ALL/carrier-pigeons", 0),
    ]);
}

pub(crate) fn cleanup_before_constrained_untap_agrees_through_player_view() {
    crate::improvise_entry_card_packet_tests::improvise_pump_trample_and_counter_payments_agree_through_player_view();
    crate::player_view_retained_cost_tests::compare_cases(&[(
        "foundation/07-turn/cleanup-discard-then-untap-maximum-choice",
        0,
    )]);
}
