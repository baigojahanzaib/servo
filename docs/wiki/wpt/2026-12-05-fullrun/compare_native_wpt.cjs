#!/usr/bin/env node
"use strict";

// Compare raw wptreport JSONs. No score is rewritten and no metadata is changed.
// Inputs must be uncompressed, from matched binary/profile/corpus runs.
function compareReports(beforeReports, afterReports) {
    function index(reports) {
        const files = new Map();
        for (const report of reports) {
            if (!Array.isArray(report.results)) throw new Error("Missing results array");
            for (const row of report.results) {
                if (typeof row.test !== "string" || !row.test || typeof row.status !== "string")
                    throw new Error("Invalid file result");
                const key = JSON.stringify([row.subsuite ?? "", row.test]);
                if (files.has(key)) throw new Error("Duplicate file identity: " + key);
                const subtests = new Map();
                if (row.subtests != null && !Array.isArray(row.subtests))
                    throw new Error("Invalid subtest list: " + key);
                // Real harness reports repeat subtest names for data-driven
                // variants. Keep every row by keying repeats on occurrence order,
                // which is stable across matched before/after runs of one corpus.
                const occurrences = new Map();
                for (const sub of row.subtests ?? []) {
                    if (typeof sub.name !== "string" || typeof sub.status !== "string")
                        throw new Error("Invalid subtest identity: " + key);
                    const seen = occurrences.get(sub.name) ?? 0;
                    occurrences.set(sub.name, seen + 1);
                    subtests.set(seen === 0 ? sub.name : sub.name + "#" + (seen + 1), sub.status);
                }
                files.set(key, {status: row.status, subtests});
            }
        }
        return files;
    }
    const before = index(beforeReports), after = index(afterReports);
    if (!before.size || !after.size) throw new Error("Both profiles must contain at least one file result");
    const out = {
        before: {files:before.size, subtests:0, passing_subtests:0, fully_passing_files:0},
        after: {files:after.size, subtests:0, passing_subtests:0, fully_passing_files:0},
        matched_files:0, matched_subtests:0, matched_subtest_passes_before:0,
        matched_subtest_passes_after:0, matched_pass_delta:0,
        missing_files:[], added_files:[], missing_subtests:[], added_subtests:[],
        gains:[], regressions:[], harness_changes:[], harness_regressions:[],
        strict_file_gains:[], strict_file_regressions:[], subtest_status_changes:[]
    };
    const goodHarness = s => s === "OK" || s === "PASS";
    const strict = r => goodHarness(r.status) && [...r.subtests.values()].every(s=>s==="PASS");
    for (const [files, stats] of [[before,out.before],[after,out.after]]) {
        for (const row of files.values()) {
            stats.subtests += row.subtests.size;
            stats.passing_subtests += [...row.subtests.values()].filter(s=>s==="PASS").length;
            if (strict(row)) stats.fully_passing_files++;
        }
    }
    const keys = [...new Set([...before.keys(),...after.keys()])].sort();
    for (const key of keys) {
        const [subsuite,test] = JSON.parse(key), a = before.get(key), b = after.get(key);
        const id = {subsuite,test};
        if (!a) {out.added_files.push(id);continue;}
        if (!b) {out.missing_files.push(id);continue;}
        out.matched_files++;
        if (a.status !== b.status) {
            const change = {...id,before:a.status,after:b.status};
            out.harness_changes.push(change);
            if (goodHarness(a.status) && !goodHarness(b.status)) out.harness_regressions.push(change);
        }
        if (!strict(a) && strict(b)) out.strict_file_gains.push(id);
        if (strict(a) && !strict(b)) out.strict_file_regressions.push(id);
        for (const name of [...new Set([...a.subtests.keys(),...b.subtests.keys()])].sort()) {
            const subid={...id,name};
            if (!a.subtests.has(name)) {out.added_subtests.push({...subid,status:b.subtests.get(name)});continue;}
            if (!b.subtests.has(name)) {out.missing_subtests.push({...subid,status:a.subtests.get(name)});continue;}
            const x=a.subtests.get(name), y=b.subtests.get(name);
            out.matched_subtests++;
            if (x==="PASS") out.matched_subtest_passes_before++;
            if (y==="PASS") out.matched_subtest_passes_after++;
            if (x===y) continue;
            const change={...subid,before:x,after:y};
            out.subtest_status_changes.push(change);
            if (x!=="PASS" && y==="PASS") out.gains.push(change);
            if (x==="PASS" && y!=="PASS") out.regressions.push(change);
        }
    }
    out.matched_pass_delta=out.gains.length-out.regressions.length;
    out.identity_changed=!!(out.missing_files.length+out.added_files.length+
        out.missing_subtests.length+out.added_subtests.length);
    out.strict_acceptance_candidate=!out.identity_changed && !out.regressions.length &&
        !out.harness_regressions.length && !out.strict_file_regressions.length &&
        !out.harness_changes.some(c=>!goodHarness(c.after)) &&
        !out.subtest_status_changes.some(c=>c.after!=="PASS" && c.before!==c.after);
    return out;
}

function selfTest() {
    function check(condition,label) {if(!condition)throw new Error("Self-test failed: "+label);}
    function row(test,status,subtests,subsuite="") {return {test,status,subsuite,subtests:subtests.map(([name,status])=>({name,status}))};}
    function report(...results){return {results};}
    const base=report(row("/a","OK",[["x","FAIL"],["y","PASS"]]),row("/b","OK",[]),row("/c","TIMEOUT",[]));
    const next=report(row("/a","OK",[["x","PASS"],["y","FAIL"]]),row("/b","CRASH",[]),row("/c","OK",[]));
    let r=compareReports([base],[next]);
    check(r.gains.length===1 && r.regressions.length===1 && r.matched_pass_delta===0,"matched transitions");
    check(r.harness_regressions.length===1 && r.strict_file_regressions.length===1 && r.strict_file_gains.length===1,"harness-only changes");
    check(!r.strict_acceptance_candidate && !r.identity_changed,"regression with same identity");
    r=compareReports([report(row("/a","OK",[["x","FAIL"]]))],[report(row("/a","OK",[["x","PASS"],["new","PASS"]]))]);
    check(r.matched_pass_delta===1 && r.added_subtests.length===1 && r.identity_changed && !r.strict_acceptance_candidate,"new passing test not counted as gain");
    r=compareReports([base],[report(row("/a","OK",[["x","FAIL"]]),row("/d","OK",[]))]);
    check(r.missing_files.length===2 && r.added_files.length===1 && r.missing_subtests.length===1 && !r.strict_acceptance_candidate,"missing identities");
    r=compareReports([report(row("/a","OK",[["x","FAIL"]]))],[report(row("/a","OK",[["x","PASS"]]))]);
    check(r.strict_acceptance_candidate && r.matched_pass_delta===1 && r.strict_file_gains.length===1,"clean improvement");
    r=compareReports([report(row("/a","OK",[],"one")),report(row("/a","OK",[],"two"))],[report(row("/a","OK",[],"one")),report(row("/a","OK",[],"two"))]);
    check(r.matched_files===2,"subsuite identity");
    let failed=false;try{compareReports([base,base],[next]);}catch(e){failed=/Duplicate file identity/.test(e.message);}
    check(failed,"reject duplicate file IDs");
    r=compareReports([report(row("/a","OK",[["x","PASS"],["x","FAIL"]]))],[report(row("/a","OK",[["x","PASS"],["x","PASS"]]))]);
    check(r.matched_subtests===2,"duplicate subtest names stay distinct by occurrence");
    check(r.matched_pass_delta===1,"occurrence-keyed duplicate comparison sees the gain");
    r=compareReports([report(row("/a","ERROR",[["x","FAIL"]]))],[report(row("/a","TIMEOUT",[["x","ERROR"]]))]);
    check(!r.strict_acceptance_candidate,"non-pass status changes require review");
    failed=false;try{compareReports([report()],[report()]);}catch(e){failed=/at least one file result/.test(e.message);}
    check(failed,"reject empty report pairs");
    return "11 synthetic regression checks passed";
}

const fs = require("node:fs");
const args = process.argv.slice(2);
try {
    if (args.length === 1 && args[0] === "--self-test") {
        console.log(selfTest());
    } else {
        const split = args.indexOf("--after");
        if (args[0] !== "--before" || split < 2 || split === args.length - 1)
            throw new Error("Usage: node compare_native_wpt.cjs --before BASE.json [BASE2.json ...] --after PATCH.json [PATCH2.json ...]");
        const load = paths => paths.map(p=>JSON.parse(fs.readFileSync(p,"utf8")));
        const result = compareReports(load(args.slice(1,split)),load(args.slice(split+1)));
        console.log(JSON.stringify(result,null,2));
        if (!result.strict_acceptance_candidate) process.exitCode=2;
    }
} catch (error) {
    console.error(error.message);
    process.exitCode=1;
}
