use std::sync::{Arc, Mutex};
use std::time::Instant;

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use uuid::Uuid;

use crate::error::HubError;
use crate::gpu::VramProbe;

pub trait Clock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

/// Tells whether a process is still running.
pub trait PidProbe: Send + Sync {
    fn is_running(&self, pid: u32) -> bool;
}

pub struct SystemPidProbe;

impl PidProbe for SystemPidProbe {
    fn is_running(&self, pid: u32) -> bool {
        let pid = Pid::from_u32(pid);
        let own = Pid::from_u32(std::process::id());
        let mut system = System::new();
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid, own]),
            true,
            ProcessRefreshKind::nothing(),
        );
        // A listing that misses this very process has failed: never free a lease on it.
        system.process(own).is_none() || system.process(pid).is_some()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LeaseRecord {
    pub lease_id: Uuid,
    pub holder: String,
    pub acquired_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    /// Process that took the lease, when it told the hub.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_pid: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LeaseStatusView {
    pub lease_id: Uuid,
    pub holder: String,
    pub acquired_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub expires_in_sec: i64,
}

impl LeaseRecord {
    pub fn to_status_view(&self, now: DateTime<Utc>) -> LeaseStatusView {
        let expires_in_sec = (self.expires_at - now).num_seconds().max(0);
        LeaseStatusView {
            lease_id: self.lease_id,
            holder: self.holder.clone(), // CLONE_REASON: view trả ra ngoài phải sở hữu; self chỉ được mượn
            acquired_at: self.acquired_at,
            expires_at: self.expires_at,
            expires_in_sec,
        }
    }
}

#[derive(Debug, Clone)]
pub enum GpuLeaseState {
    Idle,
    Acquiring { attempt_id: Uuid, holder: String },
    Held(LeaseRecord),
}

pub struct HubState {
    started_at: Instant,
    /// Trạng thái lease GPU duy nhất của cả máy.
    ///
    /// - Vì sao cần shared mutable state: mọi request HTTP đồng thời (acquire/heartbeat/release)
    ///   phải thấy và đổi cùng một trạng thái để bảo đảm tối đa một người giữ GPU.
    /// - Vì sao không dùng channel: cần kiểm tra-và-đổi trạng thái nguyên tử và trả kết quả đồng
    ///   bộ cho từng request; actor + channel sẽ thêm độ trễ và một vòng phản hồi mà không đổi
    ///   được ngữ nghĩa (vẫn phải tuần tự hóa).
    /// - Nguy cơ deadlock: dùng `std::sync::Mutex` chỉ trong hàm đồng bộ ngắn, không bao giờ giữ
    ///   guard qua `.await` và không lấy khóa thứ hai khi đang giữ khóa này. `lock_lease` bỏ qua
    ///   poison vì trạng thái luôn hợp lệ sau mỗi bước ghi.
    lease: Mutex<GpuLeaseState>,
    pub clock: Arc<dyn Clock>,
    pub vram_probe: Arc<dyn VramProbe>,
    pid_probe: Arc<dyn PidProbe>,
}

impl HubState {
    pub fn new(clock: Arc<dyn Clock>, vram_probe: Arc<dyn VramProbe>) -> Self {
        Self {
            started_at: Instant::now(),
            lease: Mutex::new(GpuLeaseState::Idle),
            clock,
            vram_probe,
            pid_probe: Arc::new(SystemPidProbe),
        }
    }

    #[must_use]
    pub fn with_pid_probe(mut self, pid_probe: Arc<dyn PidProbe>) -> Self {
        self.pid_probe = pid_probe;
        self
    }

    pub fn uptime_sec(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }

    fn lock_lease(&self) -> std::sync::MutexGuard<'_, GpuLeaseState> {
        self.lease
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn expire_if_needed(state: &mut GpuLeaseState, now: DateTime<Utc>) {
        if let GpuLeaseState::Held(record) = state {
            if now >= record.expires_at {
                *state = GpuLeaseState::Idle;
            }
        }
    }

    pub fn current_lease_view(&self) -> Option<LeaseStatusView> {
        let now = self.clock.now();
        let mut guard = self.lock_lease();
        Self::expire_if_needed(&mut guard, now);
        match &*guard {
            GpuLeaseState::Held(record) => Some(record.to_status_view(now)),
            GpuLeaseState::Idle | GpuLeaseState::Acquiring { .. } => None,
        }
    }

    /// Frees the lease when the process that took it no longer runs, so that a cancelled
    /// build does not keep the GPU locked until its TTL ends.
    pub async fn release_if_holder_exited(&self) {
        let Some((lease_id, pid)) = self.held_owner() else {
            return;
        };
        let probe = Arc::clone(&self.pid_probe);
        // The listing runs outside the lock; a probe that fails to finish keeps the lease.
        let running = tokio::task::spawn_blocking(move || probe.is_running(pid))
            .await
            .unwrap_or(true);
        if !running && self.release(Some(lease_id), false).is_ok() {
            tracing::warn!(%lease_id, pid, "lease holder process has exited; GPU lease released");
        }
    }

    fn held_owner(&self) -> Option<(Uuid, u32)> {
        match &*self.lock_lease() {
            GpuLeaseState::Held(record) => record.owner_pid.map(|pid| (record.lease_id, pid)),
            GpuLeaseState::Idle | GpuLeaseState::Acquiring { .. } => None,
        }
    }

    pub fn begin_acquire(self: &Arc<Self>, holder: &str) -> Result<AcquireGuard, HubError> {
        let now = self.clock.now();
        let mut guard = self.lock_lease();
        Self::expire_if_needed(&mut guard, now);

        match &*guard {
            GpuLeaseState::Idle => {
                let attempt_id = Uuid::new_v4();
                *guard = GpuLeaseState::Acquiring {
                    attempt_id,
                    holder: holder.to_string(),
                };
                Ok(AcquireGuard {
                    state: Arc::clone(self),
                    attempt_id,
                    holder: holder.to_string(),
                    committed: false,
                })
            }
            GpuLeaseState::Acquiring {
                holder: current, ..
            } => Err(HubError::GpuAcquiring {
                holder: current.clone(), // CLONE_REASON: lỗi trả ra phải sống lâu hơn MutexGuard đang mượn current
            }),
            GpuLeaseState::Held(record) => {
                let expires_in_sec = (record.expires_at - now).num_seconds().max(0);
                Err(HubError::GpuBusy {
                    holder: record.holder.clone(), // CLONE_REASON: lỗi trả ra phải sống lâu hơn MutexGuard đang mượn record
                    expires_in_sec,
                })
            }
        }
    }

    pub fn heartbeat(&self, lease_id: Uuid, extend_sec: u64) -> Result<LeaseStatusView, HubError> {
        let now = self.clock.now();
        let mut guard = self.lock_lease();
        Self::expire_if_needed(&mut guard, now);

        match &mut *guard {
            GpuLeaseState::Held(record) if record.lease_id == lease_id => {
                let extend = i64::try_from(extend_sec).unwrap_or(3600);
                record.expires_at = now + Duration::seconds(extend);
                Ok(record.to_status_view(now))
            }
            _ => Err(HubError::LeaseNotFound),
        }
    }

    pub fn release(&self, lease_id: Option<Uuid>, force: bool) -> Result<(), HubError> {
        let now = self.clock.now();
        let mut guard = self.lock_lease();
        Self::expire_if_needed(&mut guard, now);

        if force {
            *guard = GpuLeaseState::Idle;
            return Ok(());
        }

        match (&*guard, lease_id) {
            (GpuLeaseState::Held(record), Some(id)) if record.lease_id == id => {
                *guard = GpuLeaseState::Idle;
                Ok(())
            }
            _ => Err(HubError::LeaseNotFound),
        }
    }
}

pub struct AcquireGuard {
    state: Arc<HubState>,
    attempt_id: Uuid,
    holder: String,
    committed: bool,
}

impl AcquireGuard {
    pub fn commit(
        mut self,
        ttl_sec: u64,
        owner_pid: Option<u32>,
    ) -> Result<LeaseStatusView, HubError> {
        let now = self.state.clock.now();
        let ttl = i64::try_from(ttl_sec).unwrap_or(300);
        let record = LeaseRecord {
            lease_id: Uuid::new_v4(),
            holder: self.holder.clone(), // CLONE_REASON: AcquireGuard implement Drop nên không move được trường ra khỏi self
            acquired_at: now,
            expires_at: now + Duration::seconds(ttl),
            owner_pid,
        };
        let view = record.to_status_view(now);

        let mut guard = self.state.lock_lease();
        let still_owner = matches!(
            &*guard,
            GpuLeaseState::Acquiring { attempt_id, .. } if *attempt_id == self.attempt_id
        );
        if !still_owner {
            self.committed = true;
            return Err(HubError::LeasePreempted);
        }

        *guard = GpuLeaseState::Held(record);
        self.committed = true;
        Ok(view)
    }
}

impl Drop for AcquireGuard {
    fn drop(&mut self) {
        if !self.committed {
            let mut guard = self.state.lock_lease();
            if let GpuLeaseState::Acquiring { attempt_id, .. } = &*guard {
                if *attempt_id == self.attempt_id {
                    *guard = GpuLeaseState::Idle;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};

    use super::{PidProbe, SystemPidProbe};

    #[test]
    fn the_system_probe_tells_a_running_process_from_an_exited_one() -> std::io::Result<()> {
        // `--list` makes the test binary print its tests and exit.
        let mut child = Command::new(std::env::current_exe()?)
            .arg("--list")
            .stdout(Stdio::null())
            .spawn()?;
        let pid = child.id();
        child.wait()?;
        drop(child);

        assert!(SystemPidProbe.is_running(std::process::id()));
        assert!(!SystemPidProbe.is_running(pid));
        Ok(())
    }
}
