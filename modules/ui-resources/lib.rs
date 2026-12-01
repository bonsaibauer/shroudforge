mod decode_window_icon;
pub use decode_window_icon::rgba;

mod external_link_url;
pub use external_link_url::is_allowed_external_url;

#[cfg(windows)]
mod embedded_document;
#[cfg(windows)]
pub use embedded_document::with_embedded_document;
