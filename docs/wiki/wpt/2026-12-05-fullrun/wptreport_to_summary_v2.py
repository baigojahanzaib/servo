#!/usr/bin/env python3
"""Convert one or more wptreport JSON files to the compact wpt.fyi summary-v2 shape."""
import json, sys
STATUS={
 'OK':'O','PASS':'P','FAIL':'F','ERROR':'E','TIMEOUT':'T','SKIP':'S','CRASH':'C',
 'NOTRUN':'N','PRECONDITION_FAILED':'X','IDLE':'I','EXTERNAL':'X',
}
out={}
for path in sys.argv[1:]:
    data=json.load(open(path))
    for row in data.get('results',[]):
        key=(row.get('subsuite',''),row['test'])
        subtests=row.get('subtests',[])
        passes=sum(1 for sub in subtests if sub.get('status')=='PASS')
        item={'s':STATUS.get(row.get('status',''),'?'),'c':[passes,len(subtests)]}
        if key in out:
            old=out[key]
            # Prefer a non-harness-error duplicate, mirroring summarize_wpt.py.
            if old['s'] in ('E','C','T') and item['s'] not in ('E','C','T'):
                out[key]=item
        else:
            out[key]=item
json.dump({test:value for (_subsuite,test),value in sorted(out.items())},sys.stdout,separators=(',',':'))
print()
