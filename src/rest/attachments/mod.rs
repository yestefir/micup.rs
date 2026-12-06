mod message;
mod upload;

pub use message::MessageFile;
pub(super) use message::MessagePayload;
pub use upload::{AttachmentUpload, RefreshedAttachmentUrl};

use crate::{Error, Result};

const BINARY_CONTENT_TYPE: &str = "application/octet-stream";

fn validate_filename(filename: &str) -> Result<()> {
    if filename.is_empty() || filename.contains(['/', '\\', '\r', '\n', '\0']) {
        Err(Error::Configuration("invalid Micup attachment filename"))
    } else {
        Ok(())
    }
}

fn mime_or_default(mime: Option<&str>) -> &str {
    mime.filter(|value| !value.is_empty())
        .unwrap_or(BINARY_CONTENT_TYPE)
}
