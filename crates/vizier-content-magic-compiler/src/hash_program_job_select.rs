fn hash_job_select(hash: &mut CanonicalHasher, token: &crate::TokenSpec) {
    crate::semantic_tag::hash_extended_tag(hash, crate::semantic_tag::objects::EFFECT_JOB_SELECT);
    hash_token_spec(hash, &crate::ResolutionNumberExpression::Constant(1), token);
}
