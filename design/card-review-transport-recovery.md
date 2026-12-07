# Review transport recovery

Status: active

The first signed production batch on `bf4707dbe` produces 58,437 characters of
characterization review evidence. Its full proof is valid, but that runtime's
review-job constructor still sends the evidence inline, exceeding the existing
32,000-character contract. The broader optimization branch already attaches
large evidence; this small runtime change carries that transport behavior forward.

Preserve the live producer and coordinator while they finish and adopt the
original signed validation. The old reviewer is intentionally paused before it
can spend a failed review attempt on the known serialization error. After the
original runtime records adoption and releases the producer, a tested replacement
can deliver the complete evidence as an attachment and finish semantic review.

Publication under the replacement first requires the exact immutable adoption
history. It verifies all original signed bytes and their original tooling digest,
while still requiring clean current runtime inputs. Only an already-adopted
proposal qualifies. Initial uploads and adoption still reject obsolete tooling;
changed source, manifest, evidence, receipt or history cannot inherit the pass.
No build or test result is invented, rerun or credited to the replacement runtime.

The focused fixtures cover a large evidence payload delivered byte for byte,
initial rejection of old tooling, successful historical publication, missing
adoption history, dirty replacement tooling and changed retained artifacts.
These are workflow tests and add no cases to the engine lane. Record their
timings and run the complete separate workflow suite before switching services.

After the current batch settles, reconcile this change into main and the broader
optimization branch. Keep worker and coordinator pins aligned for new batches.
This repair does not enable the broader conditional lanes or build-cache work.
