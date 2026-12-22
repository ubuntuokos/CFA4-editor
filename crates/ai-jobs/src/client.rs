//! Job client: lifecycle on [`cfa4_tasks::JobMachine`], admission on the caller's [`Manager`].
//!
//! There is no second resource manager. A VRAM or RAM shortage is either an automatic fallback
//! path (`cfa4_tasks::plan`) or [`JobState::ResourceUnavailable`] with the job left in the
//! queue. The client never panics on a denied reservation.

use cfa4_tasks::{
    BlockReason, Decision, Grant, JobMachine, JobState, Manager, MissedStart, Monitor, NewTask, Plan, Queue, Request, Snapshot, StartMode, UtcMs, plan,
    plan_request,
};

use crate::error::{AiJobsError, denied_text};
use crate::job::{JobProgress, JobSpec};

/// What admission decided. `Queued` means the job waits; it is not a failure.
#[derive(Clone, Debug, PartialEq)]
pub enum AdmitOutcome {
    /// Resources reserved; the job is Preparing, then Running.
    Run { path: String, switched: bool, request: Request },
    /// Fits later: stay queued as [`JobState::ResourceUnavailable`].
    Wait { path: String, reasons: Vec<cfa4_tasks::WaitReason> },
    /// A result-changing path needs a person.
    NeedsApproval { path: String },
    /// No path fits this machine.
    Unavailable,
}

/// One live job held by the client.
#[derive(Clone, Debug)]
pub struct LiveJob {
    pub spec: JobSpec,
    pub machine: JobMachine,
    pub progress: JobProgress,
    pub chosen_path: Option<String>,
    /// Held while the job is Preparing or Running; released on pause, finish or cancel.
    pub grant: Option<Grant>,
}

/// In-memory client. The queue, manager, snapshot and monitor belong to the caller
/// (`cfa4-tasks`); this type only drives them.
#[derive(Clone, Debug, Default)]
pub struct JobClient {
    jobs: Vec<LiveJob>,
}

impl JobClient {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn jobs(&self) -> &[LiveJob] {
        &self.jobs
    }

    pub fn get(&self, job_id: &str) -> Option<&LiveJob> {
        self.jobs.iter().find(|j| j.spec.job_id == job_id)
    }

    fn get_mut(&mut self, job_id: &str) -> Result<&mut LiveJob, AiJobsError> {
        self.jobs.iter_mut().find(|j| j.spec.job_id == job_id).ok_or_else(|| AiJobsError::NotFound(job_id.to_owned()))
    }

    /// Create a draft. Duplicate ids are refused.
    pub fn draft(&mut self, spec: JobSpec) -> Result<&LiveJob, AiJobsError> {
        spec.validate()?;
        if self.get(&spec.job_id).is_some() {
            return Err(AiJobsError::JobField(format!("duplicate job_id {}", spec.job_id)));
        }
        self.jobs.push(LiveJob { spec, machine: JobMachine::new(), progress: JobProgress::default(), chosen_path: None, grant: None });
        self.jobs.last().ok_or_else(|| AiJobsError::JobField("job list".into()))
    }

    /// Draft → Validating, then Queued, AwaitingApproval, or a blocking state.
    pub fn validate(
        &mut self,
        job_id: &str,
        now: UtcMs,
        manager: &Manager,
        snap: &Snapshot,
        monitor: &Monitor,
        license_ok: bool,
        policy_ok: bool,
    ) -> Result<JobState, AiJobsError> {
        let plan = {
            let job = self.get_mut(job_id)?;
            job.machine.apply(JobState::Validating, now, "validate")?;
            if !policy_ok {
                job.machine.block(BlockReason::Policy, now, "blocked by policy")?;
                return Ok(job.machine.state());
            }
            if !license_ok {
                job.machine.block(BlockReason::License, now, "blocked by license")?;
                return Ok(job.machine.state());
            }
            plan(&job.spec.plan_job(), &job.spec.paths, manager, snap, monitor)
        };
        self.apply_plan_after_validate(job_id, now, &plan)
    }

    fn apply_plan_after_validate(&mut self, job_id: &str, now: UtcMs, plan: &Plan) -> Result<JobState, AiJobsError> {
        let job = self.get_mut(job_id)?;
        match &plan.decision {
            Decision::Run { path, .. } | Decision::Wait { path, .. } => {
                job.chosen_path = Some(path.clone());
                job.machine.apply(JobState::Queued, now, "validated")?;
            }
            Decision::NeedsApproval { path, .. } => {
                job.chosen_path = Some(path.clone());
                job.machine.apply(JobState::AwaitingApproval, now, "needs approval")?;
            }
            Decision::Unavailable => {
                job.machine.block(BlockReason::Dependency, now, "no path fits")?;
            }
            Decision::InvalidPaths { reason } => {
                job.machine.apply(JobState::Failed, now, reason)?;
                job.progress.error_code = Some("AIJOB_PLAN".into());
            }
        }
        Ok(job.machine.state())
    }

    /// A person approved the waiting path. The crate never writes the approval token itself.
    pub fn approve(&mut self, job_id: &str, now: UtcMs, token: &str) -> Result<JobState, AiJobsError> {
        if token.is_empty() || token.len() > crate::job::MAX_TEXT {
            return Err(AiJobsError::JobField("approval token empty or too long".into()));
        }
        let job = self.get_mut(job_id)?;
        job.spec.approval_token = Some(token.to_owned());
        job.machine.apply(JobState::Queued, now, "approved")?;
        Ok(job.machine.state())
    }

    /// Put a queued job on the shared `cfa4-tasks` queue.
    pub fn enqueue(&mut self, job_id: &str, queue: &mut Queue, now: UtcMs) -> Result<(), AiJobsError> {
        let job = self.get(job_id).ok_or_else(|| AiJobsError::NotFound(job_id.to_owned()))?;
        if job.machine.state() != JobState::Queued {
            return Err(AiJobsError::State { from: job.machine.state(), to: JobState::Queued });
        }
        let path_id = job.chosen_path.clone().ok_or_else(|| AiJobsError::Plan("no chosen path".into()))?;
        let path = job.spec.paths.iter().find(|p| p.id == path_id).ok_or_else(|| AiJobsError::Plan("chosen path missing".into()))?;
        let request = plan_request(&job.spec.plan_job(), path).ok_or_else(|| AiJobsError::Plan("path needs are not stated".into()))?;
        queue.submit(
            NewTask {
                id: job.spec.job_id.clone(),
                request,
                priority: job.spec.priority,
                start: StartMode::WhenResources,
                missed: MissedStart::RunLate,
                resumable: true,
                time_zone: None,
            },
            now,
        )?;
        Ok(())
    }

    /// Estimate, plan and reserve. Wait → ResourceUnavailable (queue), never a crash.
    /// An automatic fallback path is taken when the planner switches.
    pub fn admit(&mut self, job_id: &str, now: UtcMs, manager: &mut Manager, snap: &Snapshot, monitor: &Monitor) -> Result<AdmitOutcome, AiJobsError> {
        let (plan, job_plan, paths) = {
            let job = self.get(job_id).ok_or_else(|| AiJobsError::NotFound(job_id.to_owned()))?;
            if !matches!(job.machine.state(), JobState::Queued | JobState::ResourceUnavailable | JobState::Resuming) {
                return Err(AiJobsError::State { from: job.machine.state(), to: JobState::Preparing });
            }
            (plan(&job.spec.plan_job(), &job.spec.paths, manager, snap, monitor), job.spec.plan_job(), job.spec.paths.clone())
        };

        match plan.decision {
            Decision::Run { path, switched, .. } => {
                let exec = paths.iter().find(|p| p.id == path).ok_or_else(|| AiJobsError::Plan("planned path missing".into()))?;
                let request = plan_request(&job_plan, exec).ok_or_else(|| AiJobsError::Plan("path needs are not stated".into()))?;
                match manager.try_reserve(&request, snap, monitor) {
                    Ok(grant) => {
                        let job = self.get_mut(job_id)?;
                        if job.machine.state() == JobState::ResourceUnavailable {
                            job.machine.apply(JobState::Queued, now, "resources free")?;
                        }
                        if job.machine.state() == JobState::Resuming {
                            job.machine.apply(JobState::Queued, now, "resumed")?;
                        }
                        job.machine.apply(JobState::Preparing, now, "resources reserved")?;
                        job.machine.apply(JobState::Running, now, if switched { "running fallback path" } else { "running" })?;
                        job.chosen_path = Some(path.clone());
                        job.grant = Some(grant);
                        Ok(AdmitOutcome::Run { path, switched, request })
                    }
                    Err(cfa4_tasks::Denied::Wait { reasons }) => self.wait(job_id, now, path, reasons),
                    Err(denied) => {
                        let job = self.get_mut(job_id)?;
                        job.machine.block(BlockReason::Dependency, now, &denied_text(&denied))?;
                        Ok(AdmitOutcome::Unavailable)
                    }
                }
            }
            Decision::Wait { path, reasons, approval_now: _ } => self.wait(job_id, now, path, reasons),
            Decision::NeedsApproval { path, .. } => {
                let job = self.get_mut(job_id)?;
                if job.machine.state() == JobState::Queued {
                    job.machine.apply(JobState::NeedsUserInput, now, "needs user input")?;
                }
                job.chosen_path = Some(path.clone());
                Ok(AdmitOutcome::NeedsApproval { path })
            }
            Decision::Unavailable | Decision::InvalidPaths { .. } => {
                let job = self.get_mut(job_id)?;
                if job.machine.state() != JobState::BlockedByDependency {
                    job.machine.block(BlockReason::Dependency, now, "no path fits")?;
                }
                Ok(AdmitOutcome::Unavailable)
            }
        }
    }

    fn wait(&mut self, job_id: &str, now: UtcMs, path: String, reasons: Vec<cfa4_tasks::WaitReason>) -> Result<AdmitOutcome, AiJobsError> {
        let job = self.get_mut(job_id)?;
        if job.machine.state() != JobState::ResourceUnavailable {
            job.machine.apply(JobState::ResourceUnavailable, now, "waiting for resources")?;
        }
        job.chosen_path = Some(path.clone());
        Ok(AdmitOutcome::Wait { path, reasons })
    }

    /// Record a checkpoint: Running → Checkpointing → Running.
    pub fn checkpoint(&mut self, job_id: &str, now: UtcMs, stage: u64) -> Result<(), AiJobsError> {
        let job = self.get_mut(job_id)?;
        job.machine.apply(JobState::Checkpointing, now, "checkpoint")?;
        job.progress.checkpoint = Some(job.progress.checkpoint.map_or(stage, |c| c.max(stage)));
        job.machine.apply(JobState::Running, now, "checkpoint saved")?;
        Ok(())
    }

    pub fn pause(&mut self, job_id: &str, now: UtcMs, manager: &mut Manager) -> Result<(), AiJobsError> {
        let job = self.get_mut(job_id)?;
        job.machine.apply(JobState::Paused, now, "paused")?;
        if let Some(grant) = job.grant.take() {
            manager.release(grant.id);
        }
        Ok(())
    }

    pub fn resume(&mut self, job_id: &str, now: UtcMs) -> Result<(), AiJobsError> {
        let job = self.get_mut(job_id)?;
        job.machine.apply(JobState::Resuming, now, "resume")?;
        Ok(())
    }

    /// Finish and release the reservation on the shared manager.
    pub fn succeed(&mut self, job_id: &str, now: UtcMs, result: &str, manager: &mut Manager) -> Result<(), AiJobsError> {
        let job = self.get_mut(job_id)?;
        job.machine.apply(JobState::Succeeded, now, "succeeded")?;
        job.progress.result = Some(result.to_owned());
        job.progress.progress_milli = crate::job::MAX_PROGRESS;
        if let Some(grant) = job.grant.take() {
            manager.release(grant.id);
        }
        Ok(())
    }

    pub fn fail(&mut self, job_id: &str, now: UtcMs, code: &str, manager: &mut Manager) -> Result<(), AiJobsError> {
        let job = self.get_mut(job_id)?;
        job.machine.apply(JobState::Failed, now, code)?;
        job.progress.error_code = Some(code.to_owned());
        if let Some(grant) = job.grant.take() {
            manager.release(grant.id);
        }
        Ok(())
    }

    /// Cancel from any non-terminal state. A running queue task is cancelled too when present.
    pub fn cancel(&mut self, job_id: &str, now: UtcMs, queue: Option<&mut Queue>, manager: &mut Manager) -> Result<(), AiJobsError> {
        if let Some(queue) = queue
            && let Some(task) = queue.get(job_id)
        {
            let version = task.version;
            let _ = queue.cancel(job_id, version, now);
        }
        let job = self.get_mut(job_id)?;
        if job.machine.state().is_terminal() {
            return Err(AiJobsError::Cancelled);
        }
        job.machine.cancel(now, "cancelled")?;
        if let Some(grant) = job.grant.take() {
            manager.release(grant.id);
        }
        Ok(())
    }

    /// Rebuild a live job from a recovered queue task (journal / restart). The checkpoint is
    /// kept; the job does not start over by itself.
    pub fn recover(&mut self, spec: JobSpec, queue_state: cfa4_tasks::State, checkpoint: Option<u64>) -> Result<&LiveJob, AiJobsError> {
        spec.validate()?;
        if self.get(&spec.job_id).is_some() {
            return Err(AiJobsError::JobField(format!("duplicate job_id {}", spec.job_id)));
        }
        let state = JobState::from_queue(queue_state);
        self.jobs.push(LiveJob {
            spec,
            machine: JobMachine::from_state(state),
            progress: JobProgress { progress_milli: 0, checkpoint, result: None, error_code: None },
            chosen_path: None,
            grant: None,
        });
        self.jobs.last().ok_or_else(|| AiJobsError::JobField("job list".into()))
    }
}

/// Resource estimate of the chosen or reference path (AC-06): RAM, CPU and VRAM, or `None`
/// when the path does not state its needs.
pub fn estimate_request(spec: &JobSpec, path_id: Option<&str>) -> Option<Request> {
    let path = match path_id {
        Some(id) => spec.paths.iter().find(|p| p.id == id)?,
        None => spec.paths.iter().find(|p| p.reference)?,
    };
    plan_request(&spec.plan_job(), path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::{JobSpec, RetryPolicy};
    use cfa4_route::Vendor;
    use cfa4_tasks::budget::{Budget, BudgetSettings};
    use cfa4_tasks::manager::{Class, GpuRequest};
    use cfa4_tasks::resources::{Current, GpuCurrent, GpuNominal, Nominal};
    use cfa4_tasks::{ExecutionPath, Metric, Monitor, Priority, Provider, Queue, Tolerance};

    const GIB: u64 = 1 << 30;

    fn snap(vram_used: u64) -> Snapshot {
        Snapshot {
            nominal: Nominal {
                ram_physical_bytes: Some(32 * GIB),
                cpus_online: Some(16),
                gpus: vec![GpuNominal {
                    node: "renderD128".into(),
                    vendor: Vendor::Nvidia,
                    driver: "nvidia".into(),
                    vram_total_bytes: Some(12 * GIB),
                    drives_display: Some(false),
                }],
                ..Nominal::default()
            },
            current: Current {
                ram_available_bytes: Some(28 * GIB),
                gpus: vec![GpuCurrent { node: "renderD128".into(), vram_used_bytes: Some(vram_used), busy_percent: None }],
                ..Current::default()
            },
            notes: vec![],
        }
    }

    fn manager(s: &Snapshot) -> Manager {
        let mut m = Manager::new(Budget::new(&s.nominal, &BudgetSettings::default()));
        m.set_settle_samples(1);
        m
    }

    fn cpu_path(id: &str, reference: bool) -> ExecutionPath {
        ExecutionPath {
            id: id.into(),
            reference,
            provider: Provider::Cpu,
            ram_bytes: Some(GIB),
            vram_bytes: None,
            cpu_milli: 1000,
            units_per_second: Some(4.0),
            tolerance: (!reference).then_some(Tolerance { metric: Metric::Exact, value: 0.0, automatic: true }),
            validated_profile: None,
        }
    }

    fn gpu_path(id: &str, vram_gib: u64) -> ExecutionPath {
        ExecutionPath {
            id: id.into(),
            reference: true,
            provider: Provider::Cuda,
            ram_bytes: Some(GIB),
            vram_bytes: Some(vram_gib * GIB),
            cpu_milli: 1000,
            units_per_second: Some(20.0),
            tolerance: None,
            validated_profile: None,
        }
    }

    fn spec(id: &str, paths: Vec<ExecutionPath>) -> JobSpec {
        JobSpec {
            job_id: id.into(),
            workflow_id: "wf".into(),
            parent_job_id: None,
            input_snapshot: b"in".to_vec(),
            adapter_id: "adapter".into(),
            adapter_version: "1".into(),
            class: Class::Background,
            priority: Priority::Normal,
            timeout_ms: Some(30_000),
            retry: RetryPolicy::default(),
            paths,
            work_units: Some(40),
            approval_token: None,
        }
    }

    #[test]
    fn estimate_reads_the_reference_path() {
        let s = spec("j", vec![gpu_path("cuda", 4)]);
        let req = estimate_request(&s, None).unwrap();
        assert_eq!(req.ram_bytes, GIB);
        assert_eq!(req.gpu, Some(GpuRequest { vram_bytes: 4 * GIB, node: None, vendor: Some(Vendor::Nvidia) }));
    }

    #[test]
    fn vram_shortage_queues_as_resource_unavailable_not_failed() {
        let s = snap(0);
        let mut m = manager(&s);
        let mon = Monitor::default();
        // fill the GPU so the next job has to wait
        let fill = Request {
            class: Class::Background,
            ram_bytes: GIB,
            cpu_milli: 1000,
            gpu: Some(GpuRequest { vram_bytes: 10 * GIB, node: None, vendor: Some(Vendor::Nvidia) }),
        };
        m.try_reserve(&fill, &s, &mon).unwrap();

        let mut client = JobClient::new();
        client.draft(spec("wait-vram", vec![gpu_path("cuda", 4)])).unwrap();
        let state = client.validate("wait-vram", 1, &m, &s, &mon, true, true).unwrap();
        assert_eq!(state, JobState::Queued);
        let outcome = client.admit("wait-vram", 2, &mut m, &s, &mon).unwrap();
        assert!(matches!(outcome, AdmitOutcome::Wait { .. }), "{outcome:?}");
        let job = client.get("wait-vram").unwrap();
        assert_eq!(job.machine.state(), JobState::ResourceUnavailable);
        assert!(!job.machine.state().is_terminal());
        assert!(job.grant.is_none());
    }

    #[test]
    fn gpu_path_that_never_fits_falls_back_to_automatic_cpu() {
        let s = snap(0);
        let mut m = manager(&s);
        let mon = Monitor::default();
        let mut client = JobClient::new();
        // 64 GiB VRAM can never fit a 12 GiB card; the automatic CPU path can.
        let mut gpu = gpu_path("cuda", 64);
        gpu.reference = true;
        let cpu = cpu_path("cpu", false);
        client.draft(spec("fallback", vec![gpu, cpu])).unwrap();
        client.validate("fallback", 1, &m, &s, &mon, true, true).unwrap();
        let outcome = client.admit("fallback", 2, &mut m, &s, &mon).unwrap();
        match outcome {
            AdmitOutcome::Run { path, switched, request } => {
                assert_eq!(path, "cpu");
                assert!(switched);
                assert!(request.gpu.is_none());
            }
            other => {
                assert!(matches!(other, AdmitOutcome::Run { .. }), "expected fallback run, got {other:?}");
                return;
            }
        }
        assert_eq!(client.get("fallback").unwrap().machine.state(), JobState::Running);
        client.succeed("fallback", 3, "ok", &mut m).unwrap();
        assert_eq!(m.held_count(), 0);
    }

    #[test]
    fn license_block_and_cancel_from_running() {
        let s = snap(0);
        let mut m = manager(&s);
        let mon = Monitor::default();
        let mut client = JobClient::new();
        client.draft(spec("lic", vec![cpu_path("cpu", true)])).unwrap();
        let state = client.validate("lic", 1, &m, &s, &mon, false, true).unwrap();
        assert_eq!(state, JobState::BlockedByLicense);

        client.draft(spec("run", vec![cpu_path("cpu", true)])).unwrap();
        client.validate("run", 2, &m, &s, &mon, true, true).unwrap();
        client.admit("run", 3, &mut m, &s, &mon).unwrap();
        client.checkpoint("run", 4, 1).unwrap();
        assert_eq!(client.get("run").unwrap().progress.checkpoint, Some(1));
        let mut queue = Queue::default();
        client.cancel("run", 5, Some(&mut queue), &mut m).unwrap();
        assert_eq!(client.get("run").unwrap().machine.state(), JobState::Cancelled);
        assert_eq!(m.held_count(), 0);
    }

    #[test]
    fn recover_keeps_the_checkpoint() {
        let mut client = JobClient::new();
        client.recover(spec("old", vec![cpu_path("cpu", true)]), cfa4_tasks::State::Queued, Some(2)).unwrap();
        let job = client.get("old").unwrap();
        assert_eq!(job.machine.state(), JobState::Queued);
        assert_eq!(job.progress.checkpoint, Some(2));
    }
}
