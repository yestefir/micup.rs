use crate::{
    DEFAULT_ORIGIN, Error, MicupClientOptions, Result, authorization,
    discovery::discover_api,
    http_client,
    model::{Patch, User, is_snowflake},
    rest::{Method, RestClient, RestOptions},
};
use serde::Serialize;

#[derive(Clone, Debug, Default, Serialize)]
pub struct UserProfileEdit {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub global_name: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub avatar: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub banner: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub bio: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub pronouns: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub accent_color: Patch<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention_flags: Option<u64>,
}

/// Profile operations authenticated with the user's session token.
pub struct MicupUserSession {
    rest: RestClient,
    user: User,
}

impl MicupUserSession {
    pub async fn connect(token: impl AsRef<str>) -> Result<Self> {
        Self::connect_to(DEFAULT_ORIGIN, token).await
    }

    pub async fn connect_to(origin: &str, token: impl AsRef<str>) -> Result<Self> {
        Self::connect_to_with_rest_options(origin, token, RestOptions::default()).await
    }

    pub async fn connect_with_rest_options(
        token: impl AsRef<str>,
        options: RestOptions,
    ) -> Result<Self> {
        Self::connect_to_with_rest_options(DEFAULT_ORIGIN, token, options).await
    }

    pub async fn connect_to_with_rest_options(
        origin: &str,
        token: impl AsRef<str>,
        options: RestOptions,
    ) -> Result<Self> {
        Self::connect_to_with_options(
            origin,
            token,
            MicupClientOptions {
                rest: options,
                ..MicupClientOptions::default()
            },
        )
        .await
    }

    pub async fn connect_with_options(
        token: impl AsRef<str>,
        options: MicupClientOptions,
    ) -> Result<Self> {
        Self::connect_to_with_options(DEFAULT_ORIGIN, token, options).await
    }

    pub async fn connect_to_with_options(
        origin: &str,
        token: impl AsRef<str>,
        options: MicupClientOptions,
    ) -> Result<Self> {
        options.rest.validate()?;
        let authorization = authorization(token.as_ref(), false)?;
        let http = http_client()?;
        let api = discover_api(&http, origin).await?;
        let rest =
            RestClient::new(http, api, authorization, options.rest).with_logger(options.logger);
        let user = rest.current_user().await?;
        if user.bot || !is_snowflake(&user.id) {
            return Err(Error::Configuration(
                "the token must belong to a Micup user",
            ));
        }
        Ok(Self { rest, user })
    }

    pub fn user(&self) -> &User {
        &self.user
    }

    pub async fn edit_current_user(&mut self, edit: &UserProfileEdit) -> Result<&User> {
        if edit
            .username
            .as_deref()
            .is_some_and(|name| name.trim().is_empty() || name.encode_utf16().count() > 32)
        {
            return Err(Error::Configuration("invalid Micup username"));
        }
        for image in [&edit.avatar, &edit.banner] {
            if matches!(image, Patch::Set(value) if value.is_empty()) {
                return Err(Error::Configuration("invalid Micup profile image"));
            }
        }
        let body = serde_json::to_value(edit)?;
        if body.as_object().is_some_and(|object| object.is_empty()) {
            return Err(Error::Configuration(
                "a Micup profile edit needs at least one field",
            ));
        }
        self.user = self
            .rest
            .request(Method::PATCH, &["users", "@me"], &[], Some(&body))
            .await?;
        Ok(&self.user)
    }
}
