/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::process::Child;

use crossbeam_channel::{Receiver, Select};
use log::{debug, warn};
use profile_traits::mem::{ProfilerChan, ProfilerMsg};
use servo_base::generic_channel::SendError;
use servo_base::id::ScriptEventLoopId;

pub enum Process {
    Unsandboxed(Child),
    Sandboxed(u32),
}

impl Process {
    fn pid(&self) -> u32 {
        match self {
            Self::Unsandboxed(child) => child.id(),
            Self::Sandboxed(pid) => *pid,
        }
    }

    fn wait(&mut self) {
        match self {
            Self::Unsandboxed(child) => {
                let _ = child.wait();
            },
            Self::Sandboxed(_pid) => {
                // TODO: use nix::waitpid() on supported platforms.
                warn!("wait() is not yet implemented for sandboxed processes.");
            },
        }
    }
}

type ProcessReceiver = Receiver<Result<(), SendError>>;

/// The kind of content hosted by a managed process. Script event loops record
/// their [`ScriptEventLoopId`] so that a process death can be attributed to the
/// pipelines it hosted; service worker manager processes have no pipelines.
#[derive(Clone, Copy)]
pub(crate) enum ProcessKind {
    ScriptEventLoop(ScriptEventLoopId),
    ServiceWorkerManager,
}

pub(crate) struct ProcessManager {
    processes: Vec<(Process, ProcessReceiver, ProcessKind)>,
    mem_profiler_chan: ProfilerChan,
}

impl ProcessManager {
    pub fn new(mem_profiler_chan: ProfilerChan) -> Self {
        Self {
            processes: vec![],
            mem_profiler_chan,
        }
    }

    pub fn add(&mut self, receiver: ProcessReceiver, process: Process, kind: ProcessKind) {
        debug!("Adding process pid={}", process.pid());
        self.processes.push((process, receiver, kind));
    }

    pub fn register<'a>(&'a self, select: &mut Select<'a>) {
        for (_, receiver, _) in &self.processes {
            select.recv(receiver);
        }
    }

    pub fn receiver_at(&self, index: usize) -> &ProcessReceiver {
        let (_, receiver, _) = &self.processes[index];
        receiver
    }

    /// Remove and reap the process at `index`, returning the kind of content it
    /// hosted so the caller can recover any affected pipelines.
    #[servo_tracing::instrument(skip_all)]
    pub fn remove(&mut self, index: usize) -> ProcessKind {
        let (process, _, kind) = self.processes.swap_remove(index);
        self.reap(process);
        kind
    }

    pub(crate) fn reap(&self, mut process: Process) {
        debug!("Removing process pid={}", process.pid());
        // Unregister this process system memory profiler
        self.mem_profiler_chan
            .send(ProfilerMsg::UnregisterReporter(format!(
                "system-content-{}",
                process.pid()
            )));
        process.wait();
    }
}
