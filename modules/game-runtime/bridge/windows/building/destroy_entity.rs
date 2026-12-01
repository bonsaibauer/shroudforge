use super::format_operation_error::operation_error;
use crate::windows::provider::provider;

pub fn world_entity_destroy_handle(handle: u32) -> Result<(), String> {
    let Some(provider) = provider() else {
        return Err("KFC Runtime provider unavailable".into());
    };
    let mut outcome = 1u32;
    let ok = unsafe { (provider.world_entity_destroy_handle)(handle, &mut outcome) };
    if ok {
        Ok(())
    } else {
        Err(operation_error("runtime.world.entity.destroy", outcome))
    }
}

pub fn world_entity_destroy_handle_for_session(
    expected_session: u64,
    handle: u32,
) -> Result<(), String> {
    if expected_session == 0 {
        return Err("runtime.world.entity.destroy has no active world session".into());
    }
    let Some(provider) = provider() else {
        return Err("KFC Runtime provider unavailable".into());
    };
    let Some(destroy) = provider.world_entity_destroy_handle_for_session else {
        return Err(
            "session-bound entity destruction is unavailable in this KFC Runtime provider".into(),
        );
    };
    let mut outcome = 1u32;
    let ok = unsafe { destroy(expected_session, handle, &mut outcome) };
    if ok {
        Ok(())
    } else {
        Err(operation_error("runtime.world.entity.destroy", outcome))
    }
}
