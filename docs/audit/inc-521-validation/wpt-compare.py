#!/usr/bin/env python3
"""Compare two wptreport JSONs at test + subtest level.
Revision-mismatch handling: run_info.revision is the engine commit sha and
necessarily differs across a pre/post comparison. We do NOT require revision
equality; we report both revisions and compare by test path + subtest name only.
"""
import json, sys, collections

def load(path):
    d = json.load(open(path))
    tests = {}
    for r in d['results']:
        subs = {}
        for s in r.get('subtests') or []:
            subs[s['name']] = (s['status'], s.get('message') or '')
        tests[r['test']] = {
            'status': r['status'],
            'subtests': subs,
        }
    return d.get('run_info', {}).get('revision', '?'), tests

def main(before_path, after_path):
    b_rev, b = load(before_path)
    a_rev, a = load(after_path)
    print(f"before revision: {b_rev}")
    print(f"after revision:  {a_rev}")
    print(f"revision match: {'YES' if b_rev == a_rev else 'NO (expected — cross-commit comparison; comparing by test path + subtest name)'}")
    print()

    def sub_counts(tests):
        c = collections.Counter()
        msgs = collections.Counter()
        for t in tests.values():
            if not t['subtests']:
                c[t['status']] += 1
            for s, (st, m) in t['subtests'].items():
                c[st] += 1
                if 'targetRange' in m or 'target range' in m or 'getTargetRanges' in m:
                    msgs['target-range-related'] += 1
        return c, msgs

    bc, bm = sub_counts(b)
    ac, am = sub_counts(a)
    print("== subtest status counts ==")
    for st in sorted(set(bc) | set(ac)):
        print(f"  {st}: before={bc.get(st,0)} after={ac.get(st,0)} delta={ac.get(st,0)-bc.get(st,0):+d}")
    print(f"  target-range-related messages: before={bm.get('target-range-related',0)} after={am.get('target-range-related',0)}")
    print()

    # Per-subtest transitions
    transitions = collections.Counter()
    regressions = []
    fixes = []
    all_tests = sorted(set(b) | set(a))
    for t in all_tests:
        if t not in b:
            transitions['test-added'] += 1
            continue
        if t not in a:
            transitions['test-removed'] += 1
            continue
        names = set(b[t]['subtests']) | set(a[t]['subtests'])
        if not names:
            if b[t]['status'] != a[t]['status']:
                transitions[f"harness:{b[t]['status']}->{a[t]['status']}"] += 1
            continue
        for n in sorted(names):
            bs = b[t]['subtests'].get(n, ('MISSING', ''))[0]
            as_ = a[t]['subtests'].get(n, ('MISSING', ''))[0]
            if bs != as_:
                transitions[f"{bs}->{as_}"] += 1
                order = {'PASS': 0, 'FAIL': 1, 'ERROR': 2, 'TIMEOUT': 3, 'MISSING': 4, 'NOTRUN': 5}
                if order.get(as_, 9) < order.get(bs, 9):
                    fixes.append((t, n, bs, as_))
                elif order.get(as_, 9) > order.get(bs, 9):
                    regressions.append((t, n, bs, as_))
    print("== transitions (subtest status before->after) ==")
    for k, v in sorted(transitions.items(), key=lambda x: -x[1]):
        print(f"  {k}: {v}")
    print()
    print(f"== fixes ({len(fixes)}) ==")
    for t, n, bs, as_ in fixes[:40]:
        print(f"  {bs}->{as_}  {t} :: {n[:100]}")
    if len(fixes) > 40: print(f"  ... and {len(fixes)-40} more")
    print()
    print(f"== regressions ({len(regressions)}) ==")
    for t, n, bs, as_ in regressions[:40]:
        print(f"  {bs}->{as_}  {t} :: {n[:100]}")
    if len(regressions) > 40: print(f"  ... and {len(regressions)-40} more")

main(sys.argv[1], sys.argv[2])
