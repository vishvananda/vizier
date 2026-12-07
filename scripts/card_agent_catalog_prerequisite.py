"""Explicit blob-bound rules-text repairs needed to compile new source catalogs.

This is presentation scope, not a runtime/IR migration or card acceptance.
The catalog's exact-tree semantic review and full gate remain mandatory.
"""

import re

from card_agent_rust_test import parse

CONTRACT = "card-catalog-prerequisite-v1"


def check(value, base, before, after):
    if value is None:
        return [], set()
    if (not isinstance(value, dict) or set(value) != {
            "contract", "kind", "base", "approved_by", "reason", "files", "required_tests"}
            or value["contract"] != CONTRACT or value["kind"] != "rules-text-decoder"
            or value["base"] != base
            or any(not isinstance(value[key], str) or not 1 <= len(value[key].strip()) <= 2000
                   for key in ("approved_by", "reason"))):
        raise ValueError("catalog prerequisite requires an exact named rules-text approval")
    files, tests = value["files"], value["required_tests"]
    if not isinstance(files, dict) or not 1 <= len(files) <= 8:
        raise ValueError("catalog prerequisite requires one to eight exact presentation files")
    for path, entry in files.items():
        if (not isinstance(path, str) or not re.fullmatch(
                r"crates/(?:vizier-content-magic/src/rules_text/[a-z0-9_]+|"
                r"vizier-content-magic-compiler/src/rules_text(?:_[a-z0-9_]+)?_tests)\.rs", path)):
            raise ValueError("catalog prerequisite cannot change runtime, IR, schema or other owners")
        new = after.get(path)
        if (not new or new.get("mode") != "100644" or new.get("kind") != "blob"
                or before.get(path) == new
                or entry != {"before": before.get(path), "after": new}):
            raise ValueError("catalog prerequisite changed its exact before/after blobs")
    if (not isinstance(tests, list) or not 1 <= len(tests) <= 16
            or any(not isinstance(test, str) for test in tests) or tests != sorted(set(tests))):
        raise ValueError("catalog prerequisite needs bounded sorted exact test identities")
    for test in tests:
        spec = parse(test)
        if spec.target is not None or not (
                spec.package == "vizier-content-magic-compiler" and spec.name.startswith("rules_text_tests::")
                or spec.package == "vizier-content-magic" and spec.name.startswith("rules_text::")):
            raise ValueError("catalog prerequisite tests must exercise typed rules-text owners")
    return tests, set(files)
