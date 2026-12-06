use super::{mime_or_default, validate_filename};
use crate::{
    Error, Result,
    discovery::{is_loopback, parse},
    model::{UploadedAttachment, limits},
    rest::{Method, RequestOptions, RestClient, id},
};
use bytes::Bytes;
use reqwest::{Url, header::CONTENT_TYPE};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Clone)]
pub struct AttachmentUpload {
    pub filename: String,
    pub data: Bytes,
    pub content_type: Option<String>,
    pub description: Option<String>,
}

impl AttachmentUpload {
    pub fn new(filename: impl Into<String>, data: impl Into<Bytes>) -> Self {
        Self {
            filename: filename.into(),
            data: data.into(),
            content_type: None,
            description: None,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct RefreshedAttachmentUrl {
    pub original: String,
    pub refreshed: String,
}

#[derive(Deserialize)]
struct UploadPlan {
    attachments: [PlannedAttachment; 1],
}

#[derive(Deserialize)]
struct PlannedAttachment {
    upload_filename: String,
    content_type: Option<String>,
    #[serde(flatten)]
    transfer: Transfer,
}

#[derive(Deserialize)]
#[serde(tag = "upload_mode", rename_all = "lowercase")]
enum Transfer {
    Singlepart {
        upload_url: String,
    },
    Multipart {
        upload_id: String,
        part_size: usize,
        parts: Vec<UploadPart>,
    },
}

#[derive(Deserialize)]
struct UploadPart {
    part_number: usize,
    upload_url: String,
}

impl RestClient {
    pub async fn upload_attachment(
        &self,
        channel_id: &str,
        upload: &AttachmentUpload,
    ) -> Result<UploadedAttachment> {
        let channel_id = id(channel_id)?;
        validate_filename(&upload.filename)?;
        if upload.data.is_empty() {
            return Err(Error::Configuration("Micup attachment is empty"));
        }
        let content_type = mime_or_default(upload.content_type.as_deref());
        let plan: UploadPlan = self
            .request(
                Method::POST,
                &["channels", channel_id, "attachments"],
                &[],
                Some(&json!({"attachments": [{
                    "id": 0, "filename": upload.filename,
                    "file_size": upload.data.len(), "content_type": content_type,
                }]})),
            )
            .await?;
        let [planned] = plan.attachments;
        if planned.upload_filename.is_empty() {
            return Err(Error::UploadPlan);
        }
        let content_type = planned
            .content_type
            .as_deref()
            .filter(|value| !value.is_empty())
            .unwrap_or(content_type);
        match planned.transfer {
            Transfer::Singlepart { upload_url } => {
                self.put_attachment(
                    upload_target(&upload_url)?,
                    upload.data.clone(),
                    Some(content_type),
                )
                .await?;
            }
            Transfer::Multipart {
                upload_id,
                part_size,
                mut parts,
            } => {
                if upload_id.is_empty()
                    || part_size == 0
                    || parts.len() != upload.data.len().div_ceil(part_size)
                {
                    return Err(Error::UploadPlan);
                }
                parts.sort_unstable_by_key(|part| part.part_number);
                let targets = parts
                    .iter()
                    .enumerate()
                    .map(|(index, part)| {
                        if part.part_number != index + 1 {
                            return Err(Error::UploadPlan);
                        }
                        upload_target(&part.upload_url)
                    })
                    .collect::<Result<Vec<_>>>()?;
                for (index, target) in targets.into_iter().enumerate() {
                    let start = index * part_size;
                    let end = start.saturating_add(part_size).min(upload.data.len());
                    self.put_attachment(target, upload.data.slice(start..end), None)
                        .await?;
                }
                self.request::<Value>(
                    Method::POST, &["channels", channel_id, "attachments", "complete"], &[],
                    Some(&json!({"uploads": [{"upload_filename":planned.upload_filename,"upload_id":upload_id}]})),
                ).await?;
            }
        }
        Ok(UploadedAttachment {
            filename: upload.filename.clone(),
            upload_filename: planned.upload_filename,
            file_size: upload.data.len(),
            content_type: content_type.into(),
            description: upload.description.clone(),
            title: None,
            flags: None,
        })
    }

    pub async fn refresh_attachment_urls(
        &self,
        urls: &[&str],
    ) -> Result<Vec<RefreshedAttachmentUrl>> {
        if !(1..=limits::REFRESH_URLS).contains(&urls.len())
            || urls.iter().any(|url| url.is_empty())
        {
            return Err(Error::Configuration(
                "provide 1 to 50 nonempty Micup attachment URLs",
            ));
        }
        #[derive(Deserialize)]
        struct Response {
            refreshed_urls: Vec<RefreshedAttachmentUrl>,
        }
        let response: Response = self
            .request_with(
                Method::POST,
                &["attachments", "refresh-urls"],
                Some(&json!({"attachment_urls": urls})),
                RequestOptions {
                    idempotent: true,
                    ..RequestOptions::default()
                },
            )
            .await?;
        if response.refreshed_urls.len() != urls.len()
            || response
                .refreshed_urls
                .iter()
                .any(|url| url.original.is_empty() || url.refreshed.is_empty())
        {
            return Err(Error::UploadPlan);
        }
        Ok(response.refreshed_urls)
    }

    async fn put_attachment(&self, url: Url, bytes: Bytes, mime: Option<&str>) -> Result<()> {
        let mut request = self.http.put(url).body(bytes);
        if let Some(mime) = mime {
            request = request.header(CONTENT_TYPE, mime);
        }
        let status = request.send().await.map_err(Error::http)?.status();
        if status.is_success() {
            Ok(())
        } else {
            Err(Error::UploadFailed(status))
        }
    }
}

fn upload_target(raw: &str) -> Result<Url> {
    parse(raw, &["http", "https"])
        .filter(|url| url.scheme() == "https" || is_loopback(url))
        .ok_or(Error::UploadPlan)
}
