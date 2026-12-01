#!/bin/bash
# one sweep cell: $1=label, extra env passed by caller
pkill -9 -f feather-ui 2>/dev/null; sleep 1
rm -rf /tmp/gccfg; mkdir -p /tmp/gccfg/cfg/feather
echo "onboarded=2" > /tmp/gccfg/cfg/feather/prefs.txt
printf "CELL %s\n" "$1" >> /tmp/swresults.log
setsid env DISPLAY=:99 XDG_RUNTIME_DIR=/tmp/rt-gcsw XDG_CONFIG_HOME=/tmp/gccfg/cfg XDG_DATA_HOME=/tmp/gccfg/dat $GCENV /home/ubuntu/feather/shell-new/target/release/feather-ui "http://localhost:8912/jsbench2.html" > /tmp/gccell-launch.log 2>&1 < /dev/null &
sleep 14
grep -a "JSBENCH2" /tmp/swresults.log | tail -1
pkill -9 -f feather-ui 2>/dev/null; sleep 1
echo "--- end cell $1"
