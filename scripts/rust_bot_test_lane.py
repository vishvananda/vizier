"""Explicit bot test ownership, outside the routine backend gate."""

from __future__ import annotations

import hashlib
import json
from pathlib import Path
import re
import subprocess

from card_agent_paths import ROOT
import rust_test_lanes as analysis

POLICY = 'policy/required-tests.json'
CONTRACT = 'bot-test-report-v1'
TEST_LIMIT_SECONDS = analysis.TEST_LIMIT_SECONDS
LIMIT_SECONDS = analysis.LIMIT_SECONDS


def names(inventory):
    separate = inventory.get('separate_lanes', {})
    if not isinstance(separate, dict) or set(separate) - {'bot'}:
        raise ValueError('canonical inventory has an unknown separate test lane')
    selected = separate.get('bot', [])
    if (not isinstance(selected, list) or len(selected) > 1024
            or any(not isinstance(name, str) or not re.fullmatch(
                r'[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)+', name) for name in selected)
            or selected != sorted(set(selected))
            or not set(selected) <= set(inventory.get('selected_tests', []))
            or set(selected) & set(inventory.get('required', []))):
        raise ValueError('bot lane needs exact canonical identities outside required backend sentinels')
    if selected:
        canonical = inventory.get('selected_tests', [])
        if (canonical != sorted(set(canonical)) or inventory.get('selected_test_count') != len(canonical)
                or inventory.get('selected_tests_sha256') != hashlib.sha256(
                    ('\n'.join(canonical) + '\n').encode()).hexdigest()):
            raise ValueError('separate bot ownership requires the complete canonical fingerprint')
    return frozenset(selected)


def policy(root=ROOT):
    path = Path(root) / POLICY
    # Older pinned sources and package diagnostic fixtures have no separate lane.
    if not path.exists():
        return frozenset()
    if path.is_symlink() or not path.is_file() or path.stat().st_size > 2 * 1024 * 1024:
        raise ValueError('bot ownership must come from a bounded regular canonical inventory')
    return names(json.loads(path.read_text()))


def partition(cases, analysis_names, bot_names):
    selected = [case.selection_name for case in cases]
    if len(selected) != len(set(selected)):
        raise ValueError('canonical Rust selection contains duplicate identities')
    if analysis_names & bot_names:
        raise ValueError('analysis and bot test ownership overlap')
    missing = bot_names - {case.selection_name for case in cases}
    if missing:
        raise ValueError('bot test is missing from the compiled inventory: ' + sorted(missing)[0])
    primary, adjacent = analysis.partition(
        [case for case in cases if case.selection_name not in bot_names], analysis_names)
    return primary, adjacent, [case for case in cases if case.selection_name in bot_names]


def source(root):
    def git(value):
        return subprocess.check_output(['git', 'rev-parse', value], cwd=root, text=True).strip()
    return {'commit': git('HEAD'), 'tree': git('HEAD^{tree}'),
            'policy_sha256': hashlib.sha256((root / POLICY).read_bytes()).hexdigest()}


def report(root, results, elapsed, *, enforce_budgets=True):
    rows = [{'name': result.case.selection_name, 'result_code': result.result_code,
             'ignored': result.ignored, 'elapsed_seconds': result.elapsed_seconds}
            for result in sorted(results, key=lambda item: item.case.selection_name)]
    execution = []
    if [row['name'] for row in rows] != sorted(policy(root)):
        execution.append('bot report has missing, duplicate or unexpected tests')
    if any(row['result_code'] != 0 or row['ignored'] for row in rows):
        execution.append('every declared bot test must execute and pass')
    budgets = []
    if elapsed > LIMIT_SECONDS:
        budgets.append(f'bot execution took {elapsed:.2f}s; limit is {LIMIT_SECONDS:.2f}s')
    budgets.extend(f"{row['name']} exceeded the {TEST_LIMIT_SECONDS:g}s bot test ceiling"
                   for row in rows if row['elapsed_seconds'] > TEST_LIMIT_SECONDS)
    failures = execution + (budgets if enforce_budgets else [])
    return {'contract': CONTRACT, 'lane': 'bot', 'source': source(root), 'tests': rows,
            'elapsed_seconds': elapsed, 'limit_seconds': LIMIT_SECONDS,
            'test_limit_seconds': TEST_LIMIT_SECONDS, 'budgets_enforced': enforce_budgets,
            'complete': not execution, 'passed': not failures,
            'failures': failures, 'budget_failures': budgets}


def read_report(path, root=ROOT):
    path = Path(path)
    if path.is_symlink() or not path.is_file() or path.stat().st_size > 2 * 1024 * 1024:
        raise ValueError('bot report must be a bounded regular file')
    value = json.loads(path.read_text())
    rows = value.get('tests') if isinstance(value, dict) else None
    if (not isinstance(rows, list)
            or any(not isinstance(row, dict) or set(row) != {'name', 'result_code', 'ignored', 'elapsed_seconds'}
                   or not isinstance(row['name'], str) or type(row['result_code']) is not int
                   or type(row['ignored']) is not bool or not analysis.finite_seconds(row['elapsed_seconds'])
                   for row in rows)
            or [row['name'] for row in rows] != sorted(policy(root))
            or value.get('contract') != CONTRACT or value.get('lane') != 'bot'
            or value.get('source') != source(root) or value.get('limit_seconds') != LIMIT_SECONDS
            or value.get('test_limit_seconds') != TEST_LIMIT_SECONDS
            or not analysis.finite_seconds(value.get('elapsed_seconds'))
            or value['elapsed_seconds'] > LIMIT_SECONDS
            or any(row['result_code'] or row['ignored'] or row['elapsed_seconds'] > TEST_LIMIT_SECONDS for row in rows)
            or value.get('passed') is not True or value.get('complete') is not True
            or value.get('budgets_enforced') is not True or value.get('failures') != []):
        raise ValueError('bot report is not an exact source-bound, complete enforced pass')
    return value
