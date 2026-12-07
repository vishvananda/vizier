//! Each small scenario proves every interleaved recipient stage and checkpoint.
#[path = "player_view_placement_fixture.rs"]
mod fixture;

#[test]
fn balance_two_players_active_caster_graveyard() {
    fixture::audit("Balance", 2, "A", false);
}

#[test]
fn balance_two_players_active_caster_ordered_top() {
    fixture::audit("Balance", 2, "A", true);
}

#[test]
fn balance_two_players_other_caster_graveyard() {
    fixture::audit("Balance", 2, "B", false);
}

#[test]
fn balance_two_players_other_caster_ordered_top() {
    fixture::audit("Balance", 2, "B", true);
}

#[test]
fn balance_three_players_active_caster_graveyard() {
    fixture::audit("Balance", 3, "A", false);
}

#[test]
fn balance_three_players_active_caster_ordered_top() {
    fixture::audit("Balance", 3, "A", true);
}

#[test]
fn balance_three_players_other_caster_graveyard() {
    fixture::audit("Balance", 3, "B", false);
}

#[test]
fn balance_three_players_other_caster_ordered_top() {
    fixture::audit("Balance", 3, "B", true);
}

#[test]
fn fractional_two_players_active_caster_graveyard() {
    fixture::audit("Pox", 2, "A", false);
}

#[test]
fn fractional_two_players_active_caster_ordered_top() {
    fixture::audit("Pox", 2, "A", true);
}

#[test]
fn fractional_two_players_other_caster_graveyard() {
    fixture::audit("Pox", 2, "B", false);
}

#[test]
fn fractional_two_players_other_caster_ordered_top() {
    fixture::audit("Pox", 2, "B", true);
}

#[test]
fn fractional_three_players_active_caster_graveyard() {
    fixture::audit("Pox", 3, "A", false);
}

#[test]
fn fractional_three_players_active_caster_ordered_top() {
    fixture::audit("Pox", 3, "A", true);
}

#[test]
fn fractional_three_players_other_caster_graveyard() {
    fixture::audit("Pox", 3, "B", false);
}

#[test]
fn fractional_three_players_other_caster_ordered_top() {
    fixture::audit("Pox", 3, "B", true);
}

#[test]
fn optional_discard_two_players_active_caster_graveyard() {
    fixture::audit("Mind Bomb", 2, "A", false);
}

#[test]
fn optional_discard_two_players_active_caster_ordered_top() {
    fixture::audit("Mind Bomb", 2, "A", true);
}

#[test]
fn optional_discard_two_players_other_caster_graveyard() {
    fixture::audit("Mind Bomb", 2, "B", false);
}

#[test]
fn optional_discard_two_players_other_caster_ordered_top() {
    fixture::audit("Mind Bomb", 2, "B", true);
}

#[test]
fn optional_discard_three_players_active_caster_graveyard() {
    fixture::audit("Mind Bomb", 3, "A", false);
}

#[test]
fn optional_discard_three_players_active_caster_ordered_top() {
    fixture::audit("Mind Bomb", 3, "A", true);
}

#[test]
fn optional_discard_three_players_other_caster_graveyard() {
    fixture::audit("Mind Bomb", 3, "B", false);
}

#[test]
fn optional_discard_three_players_other_caster_ordered_top() {
    fixture::audit("Mind Bomb", 3, "B", true);
}
