use super::{mime_or_default, validate_filename};
use crate::{
    Error, Result,
    model::{
        AllowedMentions, AttachmentFlags, AttachmentReference, MessageBody, MessageNonce,
        UploadedAttachment, limits,
    },
    rest::id,
};
use bytes::Bytes;
use reqwest::{
    Body, RequestBuilder,
    multipart::{Form, Part},
};
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Clone)]
pub struct MessageFile {
    pub filename: String,
    pub data: Bytes,
    pub content_type: Option<String>,
    pub description: Option<String>,
    pub title: Option<String>,
    pub spoiler: bool,
}

impl MessageFile {
    pub fn new(filename: impl Into<String>, data: impl Into<Bytes>) -> Self {
        Self {
            filename: filename.into(),
            data: data.into(),
            content_type: None,
            description: None,
            title: None,
            spoiler: false,
        }
    }
}

pub(in crate::rest) struct MessagePayload<'a> {
    pub json: Value,
    files: &'a [MessageFile],
}

impl<'a> MessagePayload<'a> {
    pub fn new(body: &MessageBody, files: &'a [MessageFile]) -> Result<Self> {
        let mut json = serde_json::to_value(body)?;
        if let Some(mentions) = &body.allowed_mentions {
            json["allowed_mentions"] = AllowedMentions::normalize(mentions)?;
        }
        if body.embeds.as_ref().is_some_and(|embeds| {
            embeds.len() > limits::EMBEDS || embeds.iter().any(|embed| !embed.is_object())
        }) {
            return Err(Error::Configuration(
                "a Micup message supports up to ten embed objects",
            ));
        }
        if body.nonce.as_ref().is_some_and(|nonce| match nonce {
            MessageNonce::Text(value) => !(1..=32).contains(&value.chars().count()),
            MessageNonce::Number(value) => !value.as_f64().is_some_and(|number| {
                (0.0..=9_007_199_254_740_991.0).contains(&number) && number.fract() == 0.0
            }),
        }) {
            return Err(Error::Configuration("invalid Micup message nonce"));
        }
        if body.enforce_nonce && body.nonce.is_none() {
            return Err(Error::Configuration(
                "enforcing a Micup message nonce requires a nonce",
            ));
        }
        if let Some(id_value) = &body.favorite_meme_id {
            id(id_value)?;
        }
        if body.sticker_ids.len() > limits::STICKERS_PER_MESSAGE {
            return Err(Error::Configuration("too many Micup message stickers"));
        }
        for sticker in &body.sticker_ids {
            id(sticker)?;
        }
        let retained = body.attachments.as_deref().unwrap_or_default();
        let total = retained.len() + files.len() + body.uploads.len();
        if total > limits::ATTACHMENTS {
            return Err(Error::Configuration("too many Micup message attachments"));
        }
        if body.attachments.is_some() || total != 0 {
            json["attachments"] =
                Value::Array(attachment_metadata(retained, files, &body.uploads)?);
        }
        Ok(Self { json, files })
    }

    pub fn apply(&self, request: RequestBuilder) -> Result<RequestBuilder> {
        if self.files.is_empty() {
            return Ok(request.json(&self.json));
        }
        let mut form = Form::new().text("payload_json", self.json.to_string());
        for (index, file) in self.files.iter().enumerate() {
            let part =
                Part::stream_with_length(Body::from(file.data.clone()), file.data.len() as u64)
                    .file_name(file.filename.clone())
                    .mime_str(mime_or_default(file.content_type.as_deref()))
                    .map_err(|_| Error::Configuration("invalid Micup attachment content type"))?;
            form = form.part(format!("files[{index}]"), part);
        }
        Ok(request.multipart(form.percent_encode_noop()))
    }
}

fn attachment_metadata(
    retained: &[AttachmentReference],
    files: &[MessageFile],
    uploads: &[UploadedAttachment],
) -> Result<Vec<Value>> {
    let mut ids = HashSet::new();
    let mut result = Vec::new();
    for attachment in retained {
        if !ids.insert(id(&attachment.id)?) {
            return Err(Error::Configuration("duplicate Micup attachment ID"));
        }
        result.push(serde_json::to_value(attachment)?);
    }
    for (index, file) in files.iter().enumerate() {
        validate_filename(&file.filename)?;
        let mut metadata = json!({"id": index,"filename":file.filename});
        if let Some(description) = &file.description {
            metadata["description"] = json!(description);
        }
        if let Some(title) = &file.title {
            metadata["title"] = json!(title);
        }
        if file.spoiler {
            metadata["flags"] = json!(AttachmentFlags::SPOILER.bits());
        }
        result.push(metadata);
    }
    for (index, upload) in uploads.iter().enumerate() {
        validate_filename(&upload.filename)?;
        if upload.upload_filename.is_empty()
            || upload.content_type.is_empty()
            || upload.file_size == 0
        {
            return Err(Error::Configuration("invalid Micup uploaded attachment"));
        }
        let mut metadata = serde_json::to_value(upload)?;
        metadata["id"] = json!(files.len() + index);
        result.push(metadata);
    }
    Ok(result)
}
