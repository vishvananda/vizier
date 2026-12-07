#[path = "compiler_count_scaled_attached_counter.rs"]
mod source_counter;
pub(crate) use source_counter::by_source_counter;

#[cfg(test)]
#[path = "compiler_count_scaled_attached_tests.rs"]
pub(crate) mod tests;
