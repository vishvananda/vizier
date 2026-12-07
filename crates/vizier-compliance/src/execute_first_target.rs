fn first_target(choices: Option<&proto::ChoiceSet>) -> Option<&proto::TargetRef> {
    choices?.target_groups.first()?.targets.first()
}
#[cfg(test)]
#[path = "execute_goad_tests.rs"]
pub(super) mod goad_tests;
use payment::action_pays;
#[cfg(test)]
#[path = "execute_zone_move_pair_tests.rs"]
mod zone_move_pair_tests;
include!("execute_choice_values.rs");

#[cfg(test)]
#[path = "food_life_adventure_packet_tests.rs"]
mod food_life_adventure_packet_tests;
