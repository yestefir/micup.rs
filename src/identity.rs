use crate::{
    Error, MicupClient, Result,
    model::{Application, Media, Permissions, User, invite_url, is_snowflake},
};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD},
};
use url::Url;

#[derive(Clone, Copy, Debug)]
pub struct BotInviteOptions<'a> {
    pub scopes: &'a [&'a str],
    pub permissions: Option<Permissions>,
    pub guild_id: Option<&'a str>,
}

impl Default for BotInviteOptions<'_> {
    fn default() -> Self {
        Self {
            scopes: &["bot"],
            permissions: None,
            guild_id: None,
        }
    }
}

/// Reads the ID portion of a Micup bot token without making a request.
pub fn token_id(token: &str) -> Option<String> {
    let (prefix, _) = token.split_once('.')?;
    let head = prefix.trim_end_matches('=');
    if !head.is_empty() && prefix.len() - head.len() <= 2 {
        let decoded = URL_SAFE_NO_PAD
            .decode(head)
            .or_else(|_| STANDARD_NO_PAD.decode(head))
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok());
        if let Some(identifier) = decoded.filter(|identifier| is_snowflake(identifier)) {
            return Some(identifier);
        }
    }
    is_snowflake(prefix).then(|| prefix.to_owned())
}

impl MicupClient {
    pub fn token_id(&self) -> Option<String> {
        token_id(&self.token)
    }

    pub async fn bot_user(&self) -> Result<&User> {
        self.bot_user
            .get_or_try_init(|| async {
                let user = self.rest.current_user().await?;
                if !is_snowflake(&user.id) {
                    return Err(Error::Configuration("Micup current user has an invalid ID"));
                }
                Ok(user)
            })
            .await
    }

    pub async fn application(&self) -> Result<&Application> {
        self.application
            .get_or_try_init(|| async {
                let application = self.rest.current_application().await?;
                if !is_snowflake(&application.id) {
                    return Err(Error::Configuration(
                        "Micup current application has an invalid ID",
                    ));
                }
                Ok(application)
            })
            .await
    }

    pub async fn application_id(&self) -> Result<&str> {
        if let Ok(application) = self.application().await {
            Ok(&application.id)
        } else {
            Ok(&self.bot_user().await?.id)
        }
    }

    pub async fn bot_invite_url(&self, options: BotInviteOptions<'_>) -> Result<Url> {
        if options.scopes.is_empty()
            || options
                .scopes
                .iter()
                .any(|scope| scope.is_empty() || scope.chars().any(char::is_whitespace))
            || options.guild_id.is_some_and(|guild| !is_snowflake(guild))
        {
            return Err(Error::Configuration(
                "invalid Micup bot invite scopes or guild ID",
            ));
        }
        let bot = self.bot_user().await?;
        let mut url = self
            .endpoints
            .api
            .join("/oauth2/authorize")
            .expect("validated Micup API origin");
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("client_id", &bot.id)
                .append_pair("scope", &options.scopes.join(" "));
            if let Some(permissions) = options
                .permissions
                .filter(|permissions| !permissions.is_empty())
            {
                query.append_pair("permissions", &permissions.bits().to_string());
            }
            if let Some(guild) = options.guild_id {
                query.append_pair("guild_id", guild);
            }
        }
        Ok(url)
    }

    pub fn media(&self) -> Option<Media> {
        self.endpoints
            .media
            .as_ref()
            .map(|base| Media::from_validated(base.clone()))
    }

    pub fn invite_url(&self, code: &str) -> Result<Url> {
        let base = self.endpoints.invite.as_ref().ok_or(Error::Configuration(
            "Micup discovery returned no invite base",
        ))?;
        invite_url(base.as_str(), code)
    }
}
