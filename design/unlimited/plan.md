# Unlimited Edition support

Status: active

The 2ED support tracker and checked artifacts describe the current set
scope. The set's cases assert card-specific behavior. Shared rules and
portable execution belong in foundation cases and templates with
printed-card inputs.

- [Set tracker](tracker.md)
- [Supported card records](../../fixtures/card-support/2ED)
- [Unlimited compliance suite](../../compliance/suites/sets/2ED.conf)
- [Rules compliance](../rules-compliance-tests.md)
- [Chaos Orb digital behavior](../oracle-grammar-cutover.md#chaos-orb)

Use the [card pipeline](../card-pipeline.md) workflow to add or revise
support. Compile and verify the playtest pack through
`scripts/update-unlimited-playtest.sh` and run
`scripts/check-card-increment.sh` for the changed selection.
