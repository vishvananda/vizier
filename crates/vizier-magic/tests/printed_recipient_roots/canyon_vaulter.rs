use crate::pilot_actions::Pilot;

const PILOT: Pilot = Pilot {
    cards: include_str!("canyon_vaulter.jsonl"),
    oracle: "829e121f-d2fa-40ef-afc7-9b2072a949d7",
    keyword: "Flying",
    power: 0,
};

#[test]
fn crew_and_saddle_in_both_recipient_roots() {
    PILOT.payments_and_effects();
}

#[test]
fn wrong_window_nonparticipant_and_reentry() {
    PILOT.controls();
}
