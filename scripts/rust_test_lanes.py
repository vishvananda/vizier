"""Exact selection and independently bounded receipts for required analysis tests."""

from __future__ import annotations

import hashlib
import json
import math
from pathlib import Path
import re
import subprocess
from card_agent_paths import ROOT

POLICY = 'policy/required-analysis-tests.json'
STAGE = 'required-analysis-tests'
GROUP = 'required-analysis'
CONTRACT = 'required-engine-analysis-report-v1'
TEST_LIMIT_SECONDS = 300.0
LIMIT_SECONDS = 600.0


def policy(root=ROOT):
    path = root / POLICY
    if path.is_symlink() or not path.is_file() or path.stat().st_size > 512 * 1024:
        raise ValueError('required analysis policy must be a bounded regular file')
    value = json.loads(path.read_text())
    if (not isinstance(value, dict) or set(value) != {'schema', 'tests'} or value['schema'] != 1
            or not isinstance(value['tests'], list) or not 1 <= len(value['tests']) <= 128):
        raise ValueError('required analysis policy needs a bounded explicit test inventory')
    names = []
    for row in value['tests']:
        if (not isinstance(row, dict) or set(row) != {'name', 'reason'}
                or not isinstance(row['name'], str)
                or not re.fullmatch(r'[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)+', row['name'])
                or not isinstance(row['reason'], str) or not 1 <= len(row['reason'].strip()) <= 2000):
            raise ValueError('required analysis tests need exact identifiers and reasons')
        names.append(row['name'])
    if names != sorted(set(names)):
        raise ValueError('required analysis tests must be sorted and distinct')
    return frozenset(names)


def partition(cases, analysis):
    names = [case.selection_name for case in cases]
    if len(names) != len(set(names)):
        raise ValueError('canonical Rust selection contains duplicate identities')
    missing = sorted(analysis - set(names))
    if missing:
        raise ValueError('required analysis test is missing from the compiled inventory: ' + missing[0])
    return ([case for case in cases if case.selection_name not in analysis],
            [case for case in cases if case.selection_name in analysis])


def source(root=ROOT):
    def git(value):
        return subprocess.check_output(['git', 'rev-parse', value], cwd=root, text=True).strip()
    return {'commit': git('HEAD'), 'tree': git('HEAD^{tree}'),
            'policy_sha256': hashlib.sha256((root / POLICY).read_bytes()).hexdigest()}


def finite_seconds(value):
    return type(value) in (int, float) and math.isfinite(value) and value >= 0


def failures(value, names, expected_source, *, enforce_budgets=True):
    if (not isinstance(value, dict) or value.get('contract') != CONTRACT
            or value.get('source') != expected_source or value.get('lane') != 'required-analysis'
            or value.get('limit_seconds') != LIMIT_SECONDS or value.get('test_limit_seconds') != TEST_LIMIT_SECONDS
            or not finite_seconds(value.get('elapsed_seconds'))
            or not isinstance(value.get('tests'), list)):
        return ['analysis report does not bind its source, selection and fixed budget']
    rows = value['tests']
    if (any(not isinstance(row, dict) or set(row) != {'name', 'result_code', 'ignored', 'elapsed_seconds'}
            or not isinstance(row['name'], str) or type(row['result_code']) is not int
            or type(row['ignored']) is not bool or not finite_seconds(row['elapsed_seconds']) for row in rows)
            or [row['name'] for row in rows] != sorted(names)):
        return ['analysis report has missing, duplicate or unexpected test results']
    errors = []
    if any(row['result_code'] != 0 or row['ignored'] for row in rows):
        errors.append('every required analysis test must execute and pass; ignored or canceled results are not coverage')
    if enforce_budgets:
        if value['elapsed_seconds'] > LIMIT_SECONDS:
            errors.append(f"analysis execution took {value['elapsed_seconds']:.2f}s; limit is {LIMIT_SECONDS:.2f}s")
        errors.extend(f"{row['name']} took {row['elapsed_seconds']:.3f}s; limit is {TEST_LIMIT_SECONDS:.3f}s"
                      for row in rows if row['elapsed_seconds'] > TEST_LIMIT_SECONDS)
    return errors


def report(root, results, elapsed, *, enforce_budgets=True):
    value = {'contract': CONTRACT, 'lane': 'required-analysis', 'source': source(root),
             'elapsed_seconds': elapsed, 'limit_seconds': LIMIT_SECONDS,
             'test_limit_seconds': TEST_LIMIT_SECONDS, 'budgets_enforced': enforce_budgets,
             'tests': [{'name': result.case.selection_name, 'result_code': result.result_code,
                        'ignored': result.ignored, 'elapsed_seconds': result.elapsed_seconds}
                       for result in sorted(results, key=lambda item: item.case.selection_name)]}
    required = policy(root)
    execution_errors = failures(value, required, value['source'], enforce_budgets=False)
    value['budget_failures'] = [error for error in failures(value, required, value['source'])
                                if error not in execution_errors]
    value['failures'] = execution_errors + (value['budget_failures'] if enforce_budgets else [])
    value['complete'] = not execution_errors
    value['passed'] = not value['failures']
    return value


def read_report(path, root=ROOT, *, enforce_budgets=True):
    if path.is_symlink() or not path.is_file() or path.stat().st_size > 2 * 1024 * 1024:
        raise ValueError('required analysis needs a bounded regular report')
    value = json.loads(path.read_text())
    errors = failures(value, policy(root), source(root), enforce_budgets=enforce_budgets)
    if (not isinstance(value, dict) or value.get('passed') is not True
            or value.get('complete') is not True or value.get('failures') != []
            or (enforce_budgets and value.get('budgets_enforced') is not True)):
        errors.append('required analysis report is not a complete enforced pass')
    return value, errors
