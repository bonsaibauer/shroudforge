use std::{cell::RefCell, time::Instant};

struct Operation {
    id: String,
    kind: &'static str,
    started: Instant,
    entries: Vec<serde_json::Value>,
    omitted: usize,
    phase: Option<&'static str>,
    failed_mod: Option<String>,
}

thread_local! {
    static ACTIVE: RefCell<Option<Operation>> = const { RefCell::new(None) };
}

/// Keep structured diagnostics scoped to a synchronous operation on this thread.
/// Ordinary log messages and error text stay in the local log.
pub struct DiagnosticOperation {
    previous: Option<Operation>,
    _thread: std::marker::PhantomData<std::rc::Rc<()>>,
}

pub fn begin_diagnostic_operation(kind: &'static str) -> DiagnosticOperation {
    let previous = ACTIVE.replace(Some(Operation {
        id: sentry::protocol::Event::default().event_id.to_string(),
        kind,
        started: Instant::now(),
        entries: Vec::new(),
        omitted: 0,
        phase: None,
        failed_mod: None,
    }));
    DiagnosticOperation {
        previous,
        _thread: std::marker::PhantomData,
    }
}

impl Drop for DiagnosticOperation {
    fn drop(&mut self) {
        ACTIVE.replace(self.previous.take());
    }
}

/// The caller supplies a fixed phase label, separate from the local message.
pub fn diagnostic_step(level: char, phase: &'static str) {
    if !matches!(level, 'I' | 'W' | 'E') || !safe_phase(phase) {
        return;
    }
    ACTIVE.with_borrow_mut(|operation| {
        let Some(operation) = operation else { return };
        operation.phase = Some(phase);
        if operation.entries.len() >= 64 {
            operation.omitted += 1;
            return;
        }
        operation.entries.push(serde_json::json!({
            "level":level, "phase":phase, "elapsed_ms":operation.started.elapsed().as_millis()
        }));
    });
}

pub fn diagnostic_phase() -> Option<&'static str> {
    ACTIVE.with_borrow(|operation| operation.as_ref().and_then(|operation| operation.phase))
}

pub fn diagnostic_mod_failure(mod_id: &str) {
    ACTIVE.with_borrow_mut(|operation| {
        if let Some(operation) = operation.as_mut()
            && crate::sentry_telemetry::valid_mod_id(mod_id)
        {
            operation.failed_mod = Some(mod_id.to_owned());
        }
    });
}

pub(crate) fn failed_mod() -> Option<String> {
    ACTIVE.with_borrow(|operation| operation.as_ref().and_then(|op| op.failed_mod.clone()))
}

fn safe_phase(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
        })
}

pub(crate) fn snapshot() -> Option<(String, serde_json::Value)> {
    ACTIVE.with_borrow(|operation| {
        let operation = operation.as_ref().filter(|operation| safe_phase(operation.kind))?;
        Some((operation.id.clone(), serde_json::json!({
            "kind":operation.kind, "result":"failed", "steps":operation.entries, "omitted_steps":operation.omitted
        })))
    })
}

#[test]
fn nested_operations_do_not_share_their_logs() {
    let _outer = begin_diagnostic_operation("startup");
    diagnostic_step('I', "begin");
    diagnostic_mod_failure("outer-mod");
    let outer = snapshot().unwrap();
    {
        let _inner = begin_diagnostic_operation("mod-install");
        assert_eq!(failed_mod(), None);
        diagnostic_step('E', "stage-failed");
        diagnostic_mod_failure("inner.mod");
        assert_ne!(outer.0, snapshot().unwrap().0);
        assert_eq!(snapshot().unwrap().1["steps"][0]["phase"], "stage-failed");
        assert_eq!(failed_mod().as_deref(), Some("inner.mod"));
    }
    assert_eq!(snapshot().unwrap(), outer);
    assert_eq!(failed_mod().as_deref(), Some("outer-mod"));
}
