#!/usr/bin/env python3
import json, sys, collections
rows=[]
seen={}
time_starts=[]
time_ends=[]
for p in sys.argv[1:]:
    data=json.load(open(p))
    if data.get('time_start') is not None: time_starts.append(data['time_start'])
    if data.get('time_end') is not None: time_ends.append(data['time_end'])
    for r in data['results']:
        key=(r.get('subsuite',''),r['test'])
        # A valid later result replaces an earlier harness-level ERROR/CRASH/TIMEOUT
        # caused by browser restart infrastructure; otherwise keep the first result,
        # matching wpt.fyi's one-result-per-test invariant as closely as possible.
        if key not in seen or (seen[key].get('status') in ('ERROR','CRASH','TIMEOUT') and r.get('status') not in ('ERROR','CRASH','TIMEOUT')):
            seen[key]=r
rows=list(seen.values())
sub_pass=sum(sum(1 for st in r.get('subtests',[]) if st.get('status')=='PASS') for r in rows)
sub_total=sum(len(r.get('subtests',[])) for r in rows)
file_status_pass=sum(1 for r in rows if r.get('status') in ('PASS','OK'))
file_full_pass=sum(1 for r in rows if r.get('status') in ('PASS','OK') and all(st.get('status')=='PASS' for st in r.get('subtests',[])))
statuses=collections.Counter(r.get('status','') for r in rows)
substatuses=collections.Counter(st.get('status','') for r in rows for st in r.get('subtests',[]))
out={
 'test_files_total':len(rows),
 'test_files_status_pass':file_status_pass,
 'test_files_status_pass_percent':round(file_status_pass/len(rows)*100,4) if rows else 0,
 'test_files_fully_passing':file_full_pass,
 'test_files_fully_passing_percent':round(file_full_pass/len(rows)*100,4) if rows else 0,
 'subtests_passed':sub_pass,
 'subtests_total':sub_total,
 'subtests_pass_percent':round(sub_pass/sub_total*100,4) if sub_total else 0,
 'file_status_counts':dict(sorted(statuses.items())),
 'subtest_status_counts':dict(sorted(substatuses.items())),
 'time_start':min(time_starts) if time_starts else None,
 'time_end':max(time_ends) if time_ends else None,
 'duration_seconds':(max(time_ends)-min(time_starts))/1000.0 if time_starts and time_ends else None,
}
json.dump(out,sys.stdout,indent=2,sort_keys=True)
print()
