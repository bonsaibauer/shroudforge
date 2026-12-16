use crate::update_queue_storage::read_update_queue_value;

pub fn read_update_queue(root: &std::path::Path) -> serde_json::Value {
    read_update_queue_value(root)
}
