pub(super) fn is_known(id: u32) -> bool {
    vizier_content_magic::native::descriptor(id).is_some_and(|value| value.evaluator_operation)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluator_lookup_comes_from_shared_native_descriptors() {
        assert!(!is_known(222));
        assert!(!is_known(u32::MAX));
    }
}
