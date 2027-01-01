use crate::pilot_actions::Pilot;

const PILOT: Pilot = Pilot {
    cards: include_str!("reckless_velocitaur.jsonl"),
    oracle: "367420cb-e77b-4d0c-9a83-0deee28f6d36",
    keyword: "Trample",
    power: 2,
};

#[test]
fn crew_and_saddle_in_both_recipient_roots() {
    PILOT.payments_and_effects();
}

#[test]
fn wrong_window_nonparticipant_and_reentry() {
    PILOT.controls();
}
