# Printed case proofs

These fixtures preserve the printed Oracle records, cases, expected
observations and mutants for the attack-pump, draw and explore tests.
The shared Rust proof checks every case through native execution and
PlayerView, including equality of the resulting observations.

The inputs came from the former class generator, its feature policy,
the set candidate records and the foundation cases in
`00-characteristics`, `03-combat` and `05-effects`. When updating a
template, review the corresponding positive cases and mutants together.
