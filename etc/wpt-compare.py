#!/usr/bin/env python3
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.
"""Compare actual WPT report outcomes; never infer passes from expectations."""

import argparse
import hashlib
import json
import sys
import unittest
from collections import Counter
from pathlib import Path

# A candidate engine version is intentionally different. All other run-info
# fields must match, including the WPT revision when the runner reports it.
ENGINE_FIELDS = {"browser_version", "browser_build_id"}


def index_reports(reports):
    tests = {}
    run_info = None
    for report in reports:
        info = report["run_info"]
        if not isinstance(info, dict) or not info:
            raise ValueError("missing run_info")
        if run_info is None:
            run_info = info
        elif run_info != info:
            raise ValueError("inconsistent run_info within a report set")
        for result in report["results"]:
            name, status = result["test"], result["status"]
            if not isinstance(name, str) or not name or not isinstance(status, str) or not status:
                raise ValueError("invalid test identity or status")
            if name in tests:
                raise ValueError(f"duplicate test: {name}")
            subtests = {}
            for subtest in result.get("subtests", []):
                subname, substatus = subtest["name"], subtest["status"]
                if not isinstance(subname, str) or not isinstance(substatus, str) or not substatus:
                    raise ValueError("invalid subtest identity or status")
                if subname in subtests:
                    raise ValueError(f"duplicate subtest: {name} :: {subname}")
                subtests[subname] = substatus
            tests[name] = (status, subtests)
    if not tests:
        raise ValueError("empty report set")
    return run_info, tests


def tally(tests):
    return {
        "test_statuses": dict(Counter(status for status, _ in tests.values())),
        "subtest_statuses": dict(Counter(s for _, subs in tests.values() for s in subs.values())),
    }


def compare(baseline, candidate):
    base_info, base = baseline
    cand_info, cand = candidate
    mismatches = {
        key: {"baseline": base_info.get(key), "candidate": cand_info.get(key)}
        for key in sorted((base_info.keys() | cand_info.keys()) - ENGINE_FIELDS)
        if key not in base_info or key not in cand_info or base_info[key] != cand_info[key]
    }
    if mismatches:
        raise ValueError(f"incompatible run_info: {json.dumps(mismatches, sort_keys=True)}")
    test_transitions = Counter()
    subtest_transitions = Counter()
    test_changes, subtest_changes = [], []
    baseline_only_subtests, candidate_only_subtests, incomparable = [], [], []
    for name in sorted(base.keys() & cand.keys()):
        before, old_subs = base[name]
        after, new_subs = cand[name]
        test_transitions[f"{before} -> {after}"] += 1
        if before != after:
            test_changes.append([name, before, after])
        # A testharness run that did not complete cannot provide comparable
        # subtest coverage, even when some assertions were emitted before it died.
        if before != "OK" or after != "OK":
            if old_subs or new_subs or before == "OK" or after == "OK":
                incomparable.append([name, before, after, len(old_subs), len(new_subs)])
            continue
        baseline_only_subtests.extend([name, sub] for sub in sorted(old_subs.keys() - new_subs.keys()))
        candidate_only_subtests.extend([name, sub] for sub in sorted(new_subs.keys() - old_subs.keys()))
        for sub in sorted(old_subs.keys() & new_subs.keys()):
            old, new = old_subs[sub], new_subs[sub]
            subtest_transitions[f"{old} -> {new}"] += 1
            if old != new:
                subtest_changes.append([name, sub, old, new])
    baseline_only_tests = sorted(base.keys() - cand.keys())
    candidate_only_tests = sorted(cand.keys() - base.keys())
    test_regressions = [r for r in test_changes if r[-2] in {"OK", "PASS"} and r[-1] != r[-2]]
    subtest_regressions = [r for r in subtest_changes if r[-2] == "PASS" and r[-1] != "PASS"]
    newly_abnormal = [r for r in test_changes + subtest_changes if r[-1] not in {"OK", "PASS", "FAIL"}]
    # Count only FAIL -> PASS assertions as conformance gains; recovery from
    # NOTRUN, TIMEOUT or other statuses remains visible as a separate transition.
    gains = [r for r in subtest_changes if r[-2:] == ["FAIL", "PASS"]]
    coverage_complete = not (baseline_only_tests or candidate_only_tests or
                             baseline_only_subtests or candidate_only_subtests or incomparable)
    return {
        "baseline": tally(base), "candidate": tally(cand),
        "test_transitions": dict(test_transitions), "subtest_transitions": dict(subtest_transitions),
        "test_changes": test_changes, "subtest_changes": subtest_changes,
        "baseline_only_tests": baseline_only_tests, "candidate_only_tests": candidate_only_tests,
        "baseline_only_subtests": baseline_only_subtests, "candidate_only_subtests": candidate_only_subtests,
        "incomparable_harness_tests": incomparable,
        "newly_passing_failures": len(gains),
        "test_regressions": test_regressions, "subtest_regressions": subtest_regressions,
        "newly_abnormal": newly_abnormal,
        "coverage_complete": coverage_complete,
        "gate_passed": coverage_complete and not test_regressions and not subtest_regressions and not newly_abnormal,
    }


def load(paths):
    reports, provenance = [], []
    for path in paths:
        data = Path(path).read_bytes()
        reports.append(json.loads(data))
        provenance.append({"file": str(path), "sha256": hashlib.sha256(data).hexdigest()})
    return index_reports(reports), provenance


class ComparisonTests(unittest.TestCase):
    @staticmethod
    def report(status="OK", subs=None, expected="OK", name="/editing/a.html", **info):
        return {"run_info": {"product": "servo", "os": "linux", **info}, "results": [
            {"test": name, "status": status, "expected": expected, "subtests": [
                {"name": n, "status": s} for n, s in (subs or {}).items()]}
        ]}

    def diff(self, a, b):
        return compare(index_reports([a]), index_reports([b]))

    def test_actual_gain_and_regression(self):
        d = self.diff(self.report(subs={"a": "FAIL", "b": "PASS"}),
                      self.report(subs={"a": "PASS", "b": "FAIL"}))
        self.assertEqual(d["newly_passing_failures"], 1)
        self.assertEqual(len(d["subtest_regressions"]), 1)
        self.assertFalse(d["gate_passed"])

    def test_expectation_changes_are_not_gains(self):
        d = self.diff(self.report("FAIL", expected="PASS"), self.report("FAIL", expected="FAIL"))
        self.assertEqual(d["test_transitions"], {"FAIL -> FAIL": 1})
        self.assertEqual(d["newly_passing_failures"], 0)
        self.assertTrue(d["gate_passed"])

    def test_missing_assertion(self):
        d = self.diff(self.report(subs={"a": "PASS"}), self.report())
        self.assertFalse(d["coverage_complete"])
        self.assertFalse(d["gate_passed"])

    def test_harness_recovery_is_not_conformance_gain(self):
        d = self.diff(self.report("TIMEOUT", {"a": "FAIL"}), self.report(subs={"a": "PASS"}))
        self.assertEqual(d["newly_passing_failures"], 0)
        self.assertFalse(d["coverage_complete"])

    def test_missing_test(self):
        d = self.diff(self.report(name="/a"), self.report(name="/b"))
        self.assertFalse(d["gate_passed"])
        self.assertEqual(d["baseline_only_tests"], ["/a"])

    def test_reftest_regression(self):
        d = self.diff(self.report("PASS"), self.report("FAIL"))
        self.assertEqual(len(d["test_regressions"]), 1)
        self.assertFalse(d["gate_passed"])

    def test_new_crash_on_already_failing_test(self):
        d = self.diff(self.report("FAIL"), self.report("CRASH"))
        self.assertEqual(len(d["newly_abnormal"]), 1)
        self.assertFalse(d["gate_passed"])

    def test_duplicate_test(self):
        a = self.report()
        with self.assertRaises(ValueError):
            index_reports([a, a])

    def test_incompatible_environment(self):
        with self.assertRaises(ValueError):
            self.diff(self.report(debug=False), self.report(debug=True))
        self.assertTrue(self.diff(self.report(browser_version="a"),
                                  self.report(browser_version="b"))["gate_passed"])

    def test_duplicate_subtest(self):
        a = self.report(subs={"a": "PASS"})
        a["results"][0]["subtests"] *= 2
        with self.assertRaises(ValueError):
            index_reports([a])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", nargs="+")
    parser.add_argument("--candidate", nargs="+")
    parser.add_argument("--baseline-commit")
    parser.add_argument("--candidate-commit")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        result = unittest.TextTestRunner().run(unittest.defaultTestLoader.loadTestsFromTestCase(ComparisonTests))
        return 0 if result.wasSuccessful() else 1
    if not all((args.baseline, args.candidate, args.baseline_commit, args.candidate_commit)):
        parser.error("both report sets and both commit identifiers are required")
    try:
        baseline, base_files = load(args.baseline)
        candidate, cand_files = load(args.candidate)
        result = compare(baseline, candidate)
        result["provenance"] = {
            "baseline_commit": args.baseline_commit, "candidate_commit": args.candidate_commit,
            "baseline_files": base_files, "candidate_files": cand_files,
            "baseline_run_info": baseline[0], "candidate_run_info": candidate[0],
        }
    except (OSError, ValueError, KeyError, TypeError) as error:
        print(f"Cannot compare WPT reports: {error}", file=sys.stderr)
        return 2
    print(json.dumps(result, indent=2, sort_keys=True))
    return 0 if result["gate_passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
