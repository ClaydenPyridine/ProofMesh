//! Durable, scope-isolated client state for the #725 2A/2B minimal loop.
//!
//! This is deliberately a small state machine, not a scheduler or a lease
//! authority.  A future driver must still use the original MCP claim/handoff
//! APIs and reconcile an uncertain write before replaying it.  The module
//! makes the three independent cursors, deduplication, budget accounting,
//! explicit manual-review state and scope isolation testable in isolation.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub const LOOP_STATE_SCHEMA_VERSION: u32 = 1;
pub const MAX_AUTOMATIC_ITEMS: u32 = 2;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LoopScope {
    pub instance_id: String,
    /// `exploration` or `proof`; the two channels never share a write token.
    pub service: String,
    pub project_id: String,
    /// Authorized task/task-subtree scope, supplied by the project config.
    pub scope_key: String,
}

impl LoopScope {
    pub fn validate(&self) -> Result<(), String> {
        if self.instance_id.trim().is_empty()
            || self.project_id.trim().is_empty()
            || self.scope_key.trim().is_empty()
            || !matches!(self.service.as_str(), "exploration" | "proof")
        {
            return Err(
                "loop scope needs instance_id, project_id, scope_key and service=exploration|proof"
                    .into(),
            );
        }
        Ok(())
    }

    pub fn isolation_key(&self) -> String {
        format!(
            "{}|{}|{}|{}",
            self.instance_id, self.service, self.project_id, self.scope_key
        )
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LoopCursors {
    pub after_work_id: u64,
    pub since_id: u64,
    pub after_note_id: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LoopCounters {
    pub work_items_started: u32,
    pub tool_calls: u32,
    pub elapsed_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PendingWrite {
    pub kind: String,
    pub work_id: u64,
    pub agent_id: String,
    pub epoch: u64,
    pub expected_marker: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LoopState {
    pub schema_version: u32,
    pub scope: LoopScope,
    pub cursors: LoopCursors,
    /// Event ids already observed, kept in insertion order and deduplicated.
    pub seen_event_ids: Vec<u64>,
    pub counters: LoopCounters,
    /// `idle`, `running`, `handed_off`, `exhausted`, or `needs_manual_review`.
    pub status: String,
    pub pending: Option<PendingWrite>,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LoopBudget {
    /// One for manual single-shot; 2 is the hard maximum for an explicit
    /// limited loop. Background loops and subscriptions are out of scope.
    pub max_items: u32,
    pub max_tool_calls: Option<u32>,
    pub max_minutes: Option<u64>,
    /// Must be true only when the client can actually meter calls and time.
    pub measured: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LeaseHandle {
    pub work_id: u64,
    pub agent_id: String,
    pub epoch: u64,
    pub expires_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LoopReceipt {
    pub work_id: u64,
    pub result_kind: String,
    pub event_id: Option<u64>,
    pub handed_off: bool,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

impl LoopState {
    pub fn new(scope: LoopScope) -> Result<Self, String> {
        scope.validate()?;
        Ok(Self {
            schema_version: LOOP_STATE_SCHEMA_VERSION,
            scope,
            cursors: LoopCursors::default(),
            seen_event_ids: Vec::new(),
            counters: LoopCounters::default(),
            status: "idle".into(),
            pending: None,
            updated_at: now_unix(),
        })
    }

    /// Load existing state only if it belongs to the exact same
    /// instance/service/project/scope. A mismatched state file is rejected,
    /// never silently reused across projects or identities.
    pub fn load_for(path: &Path, scope: &LoopScope) -> Result<Self, String> {
        scope.validate()?;
        let raw = std::fs::read_to_string(path)
            .map_err(|error| format!("read loop state failed: {error}"))?;
        let state: Self = serde_json::from_str(raw.trim_start_matches('\u{feff}'))
            .map_err(|error| format!("invalid loop state JSON: {error}"))?;
        state.validate()?;
        if state.scope.isolation_key() != scope.isolation_key() {
            return Err(format!(
                "loop state scope mismatch: file={} requested={}",
                state.scope.isolation_key(),
                scope.isolation_key()
            ));
        }
        Ok(state)
    }

    pub fn load_or_new(path: &Path, scope: &LoopScope) -> Result<Self, String> {
        if path.exists() {
            Self::load_for(path, scope)
        } else {
            Self::new(scope.clone())
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != LOOP_STATE_SCHEMA_VERSION {
            return Err(format!(
                "unsupported loop state schema_version {}",
                self.schema_version
            ));
        }
        self.scope.validate()?;
        if !matches!(
            self.status.as_str(),
            "idle" | "running" | "handed_off" | "exhausted" | "needs_manual_review"
        ) {
            return Err(format!("invalid loop status {:?}", self.status));
        }
        Ok(())
    }

    /// Persist with a temp file + flush; callers must not treat the in-memory
    /// state as durable until this returns Ok.
    pub fn save_atomic(&mut self, path: &Path) -> Result<(), String> {
        self.validate()?;
        self.updated_at = now_unix();
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("create loop state directory failed: {error}"))?;
        }
        let temp = path.with_extension(format!("tmp-{}-{}", std::process::id(), now_unix()));
        let mut file = std::fs::File::create(&temp)
            .map_err(|error| format!("create loop state temp failed: {error}"))?;
        use std::io::Write;
        serde_json::to_writer_pretty(&mut file, self)
            .map_err(|error| format!("serialize loop state failed: {error}"))?;
        file.write_all(b"\n")
            .and_then(|_| file.sync_all())
            .map_err(|error| format!("flush loop state failed: {error}"))?;
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
        std::fs::rename(&temp, path).map_err(|error| format!("replace loop state failed: {error}"))
    }

    pub fn set_status(&mut self, status: &str) -> Result<(), String> {
        if !matches!(
            status,
            "idle" | "running" | "handed_off" | "exhausted" | "needs_manual_review"
        ) {
            return Err(format!("invalid loop status {status:?}"));
        }
        self.status = status.into();
        Ok(())
    }

    /// Cursors are monotonic; a stale/replayed page may not move them back.
    pub fn advance_work_cursor(&mut self, work_id: u64) -> Result<bool, String> {
        if work_id < self.cursors.after_work_id {
            return Err("work cursor regression rejected".into());
        }
        if work_id == self.cursors.after_work_id {
            return Ok(false);
        }
        self.cursors.after_work_id = work_id;
        Ok(true)
    }

    pub fn advance_event_cursor(&mut self, since_id: u64) -> Result<bool, String> {
        if since_id < self.cursors.since_id {
            return Err("event cursor regression rejected".into());
        }
        if since_id == self.cursors.since_id {
            return Ok(false);
        }
        self.cursors.since_id = since_id;
        Ok(true)
    }

    pub fn advance_note_cursor(&mut self, after_note_id: u64) -> Result<bool, String> {
        if after_note_id < self.cursors.after_note_id {
            return Err("note cursor regression rejected".into());
        }
        if after_note_id == self.cursors.after_note_id {
            return Ok(false);
        }
        self.cursors.after_note_id = after_note_id;
        Ok(true)
    }

    /// Returns true for a newly seen event, false for a duplicate delivery.
    pub fn see_event(&mut self, event_id: u64) -> bool {
        if self.seen_event_ids.contains(&event_id) {
            return false;
        }
        self.seen_event_ids.push(event_id);
        // Bounded dedup window; the durable cursor remains authoritative for
        // older events and the driver must read from since_id on restart.
        if self.seen_event_ids.len() > 4096 {
            let excess = self.seen_event_ids.len() - 4096;
            self.seen_event_ids.drain(0..excess);
        }
        true
    }

    pub fn mark_pending(&mut self, pending: PendingWrite) {
        self.pending = Some(pending);
        self.status = "needs_manual_review".into();
    }

    /// Reconcile by reading the original order/events first.  Only an explicit
    /// matching receipt clears the pending write; unknown results stay in
    /// manual review and must never be blindly replayed.
    pub fn reconcile(&mut self, receipt: &LoopReceipt) -> bool {
        let Some(pending) = &self.pending else {
            return true;
        };
        if receipt.work_id != pending.work_id {
            return false;
        }
        let expected = match pending.kind.as_str() {
            "handoff" => receipt.handed_off,
            _ => receipt.result_kind == pending.expected_marker,
        };
        if !expected {
            return false;
        }
        self.pending = None;
        self.status = if receipt.handed_off {
            "handed_off"
        } else {
            "idle"
        }
        .into();
        true
    }

    /// Record a completed item. `complete` is never treated as handoff; a
    /// released lease must be evidenced by the explicit handoff receipt.
    pub fn record_receipt(&mut self, receipt: &LoopReceipt) -> Result<(), String> {
        if self.pending.is_some() {
            return Err("pending write must be reconciled before recording a new receipt".into());
        }
        if let Some(event_id) = receipt.event_id {
            self.see_event(event_id);
        }
        self.counters.work_items_started = self.counters.work_items_started.saturating_add(1);
        self.status = if receipt.handed_off {
            "handed_off".into()
        } else if receipt.result_kind == "complete" {
            // A complete report keeps the lease until an explicit handoff.
            "running".into()
        } else {
            "idle".into()
        };
        Ok(())
    }

    pub fn note_tool_call(&mut self) {
        self.counters.tool_calls = self.counters.tool_calls.saturating_add(1);
    }

    pub fn add_elapsed(&mut self, seconds: u64) {
        self.counters.elapsed_seconds = self.counters.elapsed_seconds.saturating_add(seconds);
    }

    pub fn within_budget(&self, budget: &LoopBudget) -> bool {
        self.counters.work_items_started < budget.max_items
            && budget
                .max_tool_calls
                .is_none_or(|limit| self.counters.tool_calls < limit)
            && budget
                .max_minutes
                .is_none_or(|limit| self.counters.elapsed_seconds < limit.saturating_mul(60))
    }
}

impl LoopBudget {
    /// Default manual single-shot; callers may explicitly opt into at most two
    /// items. A run with unmeasurable/unbounded resource controls must not be
    /// started automatically.
    pub fn manual_single_measured(max_tool_calls: u32, max_minutes: u64) -> Self {
        Self {
            max_items: 1,
            max_tool_calls: Some(max_tool_calls),
            max_minutes: Some(max_minutes),
            measured: true,
        }
    }

    pub fn limited_loop(
        max_items: u32,
        max_tool_calls: u32,
        max_minutes: u64,
    ) -> Result<Self, String> {
        if !(1..=MAX_AUTOMATIC_ITEMS).contains(&max_items) {
            return Err(format!("max_items must be 1..={MAX_AUTOMATIC_ITEMS}"));
        }
        Ok(Self {
            max_items,
            max_tool_calls: Some(max_tool_calls),
            max_minutes: Some(max_minutes),
            measured: true,
        })
    }

    pub fn validate_for_auto_start(&self) -> Result<(), String> {
        if !(1..=MAX_AUTOMATIC_ITEMS).contains(&self.max_items) {
            return Err(format!("max_items must be 1..={MAX_AUTOMATIC_ITEMS}"));
        }
        if !self.measured {
            return Err("unmeasured budget: automatic start is forbidden".into());
        }
        if self.max_tool_calls.is_none_or(|limit| limit == 0) {
            return Err("hard max_tool_calls is required for automatic start".into());
        }
        if self.max_minutes.is_none_or(|limit| limit == 0) {
            return Err("hard max_minutes is required for automatic start".into());
        }
        Ok(())
    }
}

impl LeaseHandle {
    /// Re-check the original lease's agent/epoch/expiry plus pause/revocation
    /// before every write. A mismatched channel must use its own handle.
    pub fn authorize_write(
        &self,
        agent_id: &str,
        work_id: u64,
        epoch: u64,
        now: u64,
        paused: bool,
        revoked: bool,
    ) -> Result<(), String> {
        if paused {
            return Err("lease is paused".into());
        }
        if revoked {
            return Err("lease is revoked".into());
        }
        if now >= self.expires_at {
            return Err("lease expired".into());
        }
        if self.agent_id != agent_id || self.work_id != work_id || self.epoch != epoch {
            return Err("lease agent/work/epoch mismatch".into());
        }
        Ok(())
    }
}

pub fn preview_output(state: &LoopState) -> Value {
    json!({
        "read_only_state": true,
        "scope": state.scope,
        "cursors": state.cursors,
        "status": state.status,
        "counters": state.counters,
        "pending_write": state.pending,
        "note": "State preview only; driver must use original MCP APIs for any claim/write.",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope() -> LoopScope {
        LoopScope {
            instance_id: "inst-a".into(),
            service: "exploration".into(),
            project_id: "parity-725".into(),
            scope_key: "task-a:subtree-1".into(),
        }
    }

    #[test]
    fn scope_isolation_rejects_cross_project_and_cross_instance_state() {
        let dir = std::env::temp_dir().join(format!("pm-loop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("state.json");
        let mut state = LoopState::new(scope()).unwrap();
        state.advance_work_cursor(7).unwrap();
        state.save_atomic(&path).unwrap();
        let loaded = LoopState::load_for(&path, &scope()).unwrap();
        assert_eq!(loaded.cursors.after_work_id, 7);
        let mut other = scope();
        other.project_id = "other-project".into();
        assert!(LoopState::load_for(&path, &other).is_err());
        let mut other = scope();
        other.service = "proof".into();
        assert!(LoopState::load_for(&path, &other).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cursors_are_independent_monotonic_and_dedup_survives_redelivery() {
        let mut state = LoopState::new(scope()).unwrap();
        assert!(state.advance_work_cursor(10).unwrap());
        assert!(!state.advance_work_cursor(10).unwrap());
        assert!(state.advance_work_cursor(4).is_err());
        assert!(state.advance_event_cursor(3).unwrap());
        assert!(state.advance_note_cursor(8).unwrap());
        assert_eq!(state.cursors.after_work_id, 10);
        assert_eq!(state.cursors.since_id, 3);
        assert_eq!(state.cursors.after_note_id, 8);
        assert!(state.see_event(3));
        assert!(!state.see_event(3));
        assert!(state.see_event(4));
    }

    #[test]
    fn pending_write_needs_reconciliation_and_complete_is_not_handoff() {
        let mut state = LoopState::new(scope()).unwrap();
        state.mark_pending(PendingWrite {
            kind: "publish_exploration".into(),
            work_id: 9,
            agent_id: "ada".into(),
            epoch: 2,
            expected_marker: "observation".into(),
        });
        assert_eq!(state.status, "needs_manual_review");
        assert!(!state.reconcile(&LoopReceipt {
            work_id: 9,
            result_kind: "other".into(),
            event_id: None,
            handed_off: false,
        }));
        assert!(state.pending.is_some());
        assert!(state.reconcile(&LoopReceipt {
            work_id: 9,
            result_kind: "observation".into(),
            event_id: Some(12),
            handed_off: false,
        }));
        assert!(state.pending.is_none());
        state
            .record_receipt(&LoopReceipt {
                work_id: 9,
                result_kind: "complete".into(),
                event_id: Some(13),
                handed_off: false,
            })
            .unwrap();
        assert_eq!(state.status, "running");
        state
            .record_receipt(&LoopReceipt {
                work_id: 9,
                result_kind: "handoff".into(),
                event_id: Some(14),
                handed_off: true,
            })
            .unwrap();
        assert_eq!(state.status, "handed_off");
    }

    #[test]
    fn unmeasured_or_unbounded_budget_cannot_auto_start_and_max_two_items() {
        assert!(LoopBudget::limited_loop(3, 10, 5).is_err());
        assert!(LoopBudget::limited_loop(2, 10, 5).is_ok());
        let mut budget = LoopBudget::manual_single_measured(4, 3);
        budget.measured = false;
        assert!(budget.validate_for_auto_start().is_err());
        budget.measured = true;
        budget.max_tool_calls = None;
        assert!(budget.validate_for_auto_start().is_err());
        let mut state = LoopState::new(scope()).unwrap();
        let budget = LoopBudget::manual_single_measured(4, 3);
        state.note_tool_call();
        assert!(state.within_budget(&budget));
        state.add_elapsed(180);
        assert!(!state.within_budget(&budget));
    }

    #[test]
    fn lease_rejects_old_epoch_expiry_pause_revocation_and_wrong_channel() {
        let lease = LeaseHandle {
            work_id: 9,
            agent_id: "ada".into(),
            epoch: 2,
            expires_at: 1000,
        };
        assert!(lease
            .authorize_write("ada", 9, 2, 500, false, false)
            .is_ok());
        assert!(lease
            .authorize_write("ada", 9, 1, 500, false, false)
            .is_err());
        assert!(lease
            .authorize_write("bob", 9, 2, 500, false, false)
            .is_err());
        assert!(lease
            .authorize_write("ada", 9, 2, 500, true, false)
            .is_err());
        assert!(lease
            .authorize_write("ada", 9, 2, 500, false, true)
            .is_err());
        assert!(lease
            .authorize_write("ada", 9, 2, 1000, false, false)
            .is_err());
    }
}
