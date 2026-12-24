//! CR 702.96 and 702.148: lower the printed and text-changed casting forms through the
//! same Oracle compiler. No resolution-time text or card identity dispatch.
#[cfg(all(test, feature = "oracle-grammar"))]
#[path = "compiler_overload_tests.rs"]
mod tests;

#[cfg(all(test, feature = "oracle-grammar"))]
#[path = "compiler_cleave_tests.rs"]
mod cleave_tests;
