//! Color lists in rules-text fragments, in Oracle's canonical pair order.
use super::super::TermCase;
use super::super::token::RulesTextToken;
use super::TokenBuilder;

pub(in super::super) fn append_colors(output: &mut TokenBuilder, values: &[crate::ManaColor]) {
    append_color_values(output, values);
}

pub(in super::super) fn append_canonical_oracle_colors(
    output: &mut TokenBuilder,
    values: &[crate::ManaColor],
) {
    let ordered_pair;
    let values = if let [first, second] = values {
        ordered_pair = oracle_color_pair_order(*first, *second);
        &ordered_pair
    } else {
        values
    };
    append_color_values(output, values);
}

fn append_color_values(output: &mut TokenBuilder, values: &[crate::ManaColor]) {
    for (index, value) in values.iter().enumerate() {
        if index != 0 {
            output.text(" or ");
        }
        output.token(RulesTextToken::Color(*value, TermCase::Lowercase));
    }
}

fn oracle_color_pair_order(
    first: crate::ManaColor,
    second: crate::ManaColor,
) -> [crate::ManaColor; 2] {
    use crate::ManaColor::{Black, Blue, Green, Red, White};
    match (first, second) {
        (White, Blue) | (Blue, White) => [White, Blue],
        (Blue, Black) | (Black, Blue) => [Blue, Black],
        (Black, Red) | (Red, Black) => [Black, Red],
        (Red, Green) | (Green, Red) => [Red, Green],
        (Green, White) | (White, Green) => [Green, White],
        (White, Black) | (Black, White) => [White, Black],
        (Blue, Red) | (Red, Blue) => [Blue, Red],
        (Black, Green) | (Green, Black) => [Black, Green],
        (Red, White) | (White, Red) => [Red, White],
        (Green, Blue) | (Blue, Green) => [Green, Blue],
        _ => [first, second],
    }
}
