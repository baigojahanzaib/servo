/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Memory profiling functions.

use std::borrow::ToOwned;
use std::collections::HashMap;
use std::fs::File;
use std::thread;
use std::time::{Duration, Instant};

use log::{debug, warn};
use profile_traits::mem::{
    MemoryReport, MemoryReportResult, ProfilerChan, ProfilerMsg, Report, Reporter, ReporterRequest,
    ReporterOutcome, ReporterStatus, ReportsChan,
};
use servo_base::generic_channel::{self, GenericCallback, GenericReceiver, TryReceiveError};

use crate::system_reporter;

const LOG_FILE_VAR: &str = "UNTRACKED_LOG_FILE";

pub struct Profiler {
    /// The port through which messages are received.
    pub port: GenericReceiver<ProfilerMsg>,

    /// Registered memory reporters.
    reporters: HashMap<String, Reporter>,
}

impl Profiler {
    pub fn create() -> ProfilerChan {
        let (chan, port) = generic_channel::channel().unwrap();

        if servo_allocator::is_tracking_unmeasured() && std::env::var(LOG_FILE_VAR).is_err() {
            eprintln!("Allocation tracking is enabled but {LOG_FILE_VAR} is unset.");
            servo_allocator::disable_unmeasured_tracking();
        }

        // Always spawn the memory profiler. If there is no timer thread it won't receive regular
        // `Print` events, but it will still receive the other events.
        thread::Builder::new()
            .name("MemoryProfiler".to_owned())
            .spawn(move || {
                let mut mem_profiler = Profiler::new(port);
                mem_profiler.start();
            })
            .expect("Thread spawning failed");

        let mem_profiler_chan = ProfilerChan(chan);

        // Register the system memory reporter, which will run on its own thread. It never needs to
        // be unregistered, because as long as the memory profiler is running the system memory
        // reporter can make measurements.
        let callback = GenericCallback::new(|message| {
            let request: ReporterRequest = message.unwrap();
            system_reporter::collect_reports(request)
        })
        .expect("Could not create system reporter callback");
        mem_profiler_chan.send(ProfilerMsg::RegisterReporter(
            "system-main".to_owned(),
            Reporter(callback),
        ));

        mem_profiler_chan
    }

    pub fn new(port: GenericReceiver<ProfilerMsg>) -> Profiler {
        Profiler {
            port,
            reporters: HashMap::new(),
        }
    }

    pub fn start(&mut self) {
        while let Ok(msg) = self.port.recv() {
            if !self.handle_msg(msg) {
                break;
            }
        }
    }

    fn handle_msg(&mut self, msg: ProfilerMsg) -> bool {
        match msg {
            ProfilerMsg::RegisterReporter(name, reporter) => {
                debug!("Registering memory reporter: {}", name);
                // Panic if it has already been registered.
                let name_clone = name.clone();
                match self.reporters.insert(name, reporter) {
                    None => true,
                    Some(_) => panic!("RegisterReporter: '{}' name is already in use", name_clone),
                }
            },

            ProfilerMsg::UnregisterReporter(name) => {
                debug!("Unregistering memory reporter: {}", name);
                // A reporter can go missing when a content process exits
                // abruptly or teardown messages race the registration; a
                // profiler bookkeeping mismatch must never be fatal to the
                // browser, so warn and continue instead of panicking.
                match self.reporters.remove(&name) {
                    Some(_) => true,
                    None => {
                        warn!("UnregisterReporter: '{}' name is unknown", name);
                        true
                    },
                }
            },

            ProfilerMsg::Report(sender) => {
                let main_pid = std::process::id();

                let (reports, reporter_statuses) = self.collect_reports(Duration::from_secs(20));
                // Turn the pid -> reports map into a vector and add the
                // hint to find the main process.
                let results: Vec<MemoryReport> = reports
                    .into_iter()
                    .map(|(pid, reports)| MemoryReport {
                        pid,
                        reports,
                        is_main_process: pid == main_pid,
                    })
                    .collect();
                let _ = sender.send(MemoryReportResult {
                    results,
                    reporter_statuses,
                });

                if let Ok(value) = std::env::var(LOG_FILE_VAR) {
                    match File::create(&value) {
                        Ok(file) => {
                            servo_allocator::dump_unmeasured(file);
                        },
                        Err(error) => {
                            log::error!("Error creating log file: {error:?}");
                        },
                    }
                }
                true
            },
            ProfilerMsg::Exit => false,
        }
    }

    /// Collect all replies against one shared deadline; preserve missing
    /// reporter identities instead of silently treating absent data as zero.
    fn collect_reports(
        &self,
        timeout: Duration,
    ) -> (HashMap<u32, Vec<Report>>, Vec<ReporterStatus>) {
        let deadline = Instant::now() + timeout;
        let mut result = HashMap::new();
        let mut statuses = Vec::new();
        let mut pending = Vec::new();
        for (name, reporter) in &self.reporters {
            let Some((chan, port)) = generic_channel::channel() else {
                statuses.push(failed_status(name, ReporterOutcome::ChannelFailed));
                continue;
            };
            if reporter.collect_reports(ReportsChan(chan)).is_err() {
                statuses.push(failed_status(name, ReporterOutcome::DispatchFailed));
                continue;
            }
            pending.push((name, port));
        }
        for (name, port) in pending {
            let remaining = deadline.saturating_duration_since(Instant::now());
            // Even after the deadline, harvest replies already queued by
            // other reporters without waiting for any additional replies.
            let reply = if remaining.is_zero() {
                port.try_recv()
            } else {
                port.try_recv_timeout(remaining)
            };
            match reply {
                Ok(mut reports) => {
                    statuses.push(ReporterStatus {
                        name: name.clone(),
                        pid: Some(reports.pid),
                        report_count: reports.reports.len(),
                        outcome: ReporterOutcome::Received,
                    });
                    result
                        .entry(reports.pid)
                        .or_insert(vec![])
                        .append(&mut reports.reports);
                },
                Err(error) => {
                    let outcome = match error {
                        TryReceiveError::Empty => ReporterOutcome::TimedOut,
                        TryReceiveError::ReceiveError(_) => ReporterOutcome::ReplyFailed,
                    };
                    warn!("Memory reporter '{name}' failed: {outcome:?}");
                    statuses.push(failed_status(name, outcome));
                },
            }
        }
        statuses.sort_by(|a, b| a.name.cmp(&b.name));
        (result, statuses)
    }
}

fn failed_status(name: &str, outcome: ReporterOutcome) -> ReporterStatus {
    ReporterStatus {
        name: name.to_owned(),
        pid: None,
        report_count: 0,
        outcome,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use profile_traits::mem::ProcessReports;

    #[test]
    fn reports_distinguish_zero_leaves_from_missing_and_late_replies() {
        let (_sender, receiver) = generic_channel::channel().unwrap();
        let mut profiler = Profiler::new(receiver);
        let (held_sender, held_receiver) = std::sync::mpsc::channel();
        let responsive = GenericCallback::new(|request: Result<ReporterRequest, _>| {
            request.unwrap().reports_channel.send(ProcessReports::new(vec![]));
        }).unwrap();
        let delayed = GenericCallback::new(move |request: Result<ReporterRequest, _>| {
            held_sender.send(request.unwrap().reports_channel).unwrap();
        }).unwrap();
        profiler.reporters.insert("responsive".into(), Reporter(responsive));
        profiler.reporters.insert("delayed".into(), Reporter(delayed));

        let (reports, statuses) = profiler.collect_reports(Duration::from_millis(50));
        assert_eq!(statuses.len(), 2);
        assert_eq!(statuses[0].name, "delayed");
        assert_eq!(statuses[0].outcome, ReporterOutcome::TimedOut);
        assert_eq!(statuses[0].pid, None);
        assert_eq!(statuses[1].name, "responsive");
        assert_eq!(statuses[1].outcome, ReporterOutcome::Received);
        assert_eq!(statuses[1].report_count, 0);
        assert!(reports.contains_key(&std::process::id()));

        // Receiver was dropped by the collector; sending this must not panic.
        held_receiver.recv().unwrap().send(ProcessReports::new(vec![]));
    }
}
