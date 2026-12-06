use super::{Emoji, Guild, Member, Role, User};
use crate::{Error, Result, discovery::web_url};
use base64::{Engine, engine::general_purpose::STANDARD};
use url::Url;

pub fn image_data(content_type: &str, data: &[u8]) -> Result<String> {
    if content_type.is_empty() || data.is_empty() {
        return Err(Error::Configuration(
            "image data needs a content type and bytes",
        ));
    }
    Ok(format!(
        "data:{content_type};base64,{}",
        STANDARD.encode(data)
    ))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpg,
    #[default]
    Webp,
    Gif,
    Avif,
}

impl ImageFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpg => "jpg",
            Self::Webp => "webp",
            Self::Gif => "gif",
            Self::Avif => "avif",
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ImageOptions {
    pub format: ImageFormat,
    pub size: Option<std::num::NonZeroU32>,
}

#[derive(Clone, Debug)]
pub struct Media(Url);

impl Media {
    pub fn new(base: &str) -> Result<Self> {
        web_url(base)
            .map(Self)
            .ok_or(Error::Configuration("invalid Micup media base URL"))
    }

    pub(crate) fn from_validated(base: Url) -> Self {
        Self(base)
    }

    pub fn base(&self) -> &Url {
        &self.0
    }

    pub fn user_avatar(&self, user: &User, options: ImageOptions) -> Option<Url> {
        self.image(
            &["avatars", &user.id],
            user.avatar.as_deref()?,
            options,
            None,
        )
    }

    pub fn user_banner(&self, user: &User, options: ImageOptions) -> Option<Url> {
        self.image(
            &["banners", &user.id],
            user.banner.as_deref()?,
            options,
            None,
        )
    }

    pub fn member_avatar(
        &self,
        guild: &str,
        member: &Member,
        options: ImageOptions,
    ) -> Option<Url> {
        let user = member.user.as_ref()?;
        if let Some(avatar) = member.avatar.as_deref().filter(|avatar| !avatar.is_empty()) {
            self.image(
                &["guilds", guild, "users", &user.id, "avatars"],
                avatar,
                options,
                None,
            )
        } else {
            self.user_avatar(user, options)
        }
    }

    pub fn guild_icon(&self, guild: &Guild, options: ImageOptions) -> Option<Url> {
        self.image(&["icons", &guild.id], guild.icon.as_deref()?, options, None)
    }

    pub fn guild_banner(&self, guild: &Guild, options: ImageOptions) -> Option<Url> {
        self.image(
            &["banners", &guild.id],
            guild.banner.as_deref()?,
            options,
            None,
        )
    }

    pub fn guild_splash(&self, guild: &Guild, options: ImageOptions) -> Option<Url> {
        self.image(
            &["splashes", &guild.id],
            guild.splash.as_deref()?,
            options,
            None,
        )
    }

    pub fn role_icon(&self, role: &Role, options: ImageOptions) -> Option<Url> {
        self.image(
            &["role-icons", &role.id],
            role.icon.as_deref()?,
            options,
            None,
        )
    }

    pub fn emoji_image(&self, emoji: &Emoji, options: ImageOptions) -> Option<Url> {
        self.image(
            &["emojis"],
            emoji.id.as_deref()?,
            options,
            Some(emoji.animated),
        )
    }

    pub fn sticker_image(&self, sticker: &str, options: ImageOptions) -> Option<Url> {
        self.image(&["stickers"], sticker, options, Some(false))
    }

    fn image(
        &self,
        segments: &[&str],
        value: &str,
        options: ImageOptions,
        animated: Option<bool>,
    ) -> Option<Url> {
        if value.is_empty() || segments.iter().any(|part| matches!(*part, "" | "." | "..")) {
            return None;
        }
        let mut url = self.0.clone();
        url.path_segments_mut()
            .ok()?
            .pop_if_empty()
            .extend(segments.iter().copied())
            .push(&format!("{value}.{}", options.format.extension()));
        if animated.unwrap_or_else(|| value.starts_with("a_"))
            && matches!(options.format, ImageFormat::Png | ImageFormat::Jpg)
        {
            url.query_pairs_mut().append_pair("animated", "false");
        }
        if let Some(size) = options.size {
            url.query_pairs_mut().append_pair("size", &size.to_string());
        }
        Some(url)
    }
}

pub fn invite_url(base: &str, code: &str) -> Result<Url> {
    if matches!(code, "" | "." | "..") {
        return Err(Error::Configuration("a Micup invite code is required"));
    }
    let mut url = web_url(base).ok_or(Error::Configuration("invalid Micup invite base URL"))?;
    url.path_segments_mut()
        .expect("validated Micup invite URL")
        .pop_if_empty()
        .push(code);
    Ok(url)
}
