use super::{ChannelResource, MessageResource, UserResource};
use crate::{
    Result,
    model::{ImageOptions, MessageBody},
};
use url::Url;

impl UserResource {
    pub fn avatar_url(&self, options: ImageOptions) -> Option<Url> {
        self.resources.media()?.user_avatar(&self.raw, options)
    }

    pub fn banner_url(&self, options: ImageOptions) -> Option<Url> {
        self.resources.media()?.user_banner(&self.raw, options)
    }

    pub async fn fetch(&self) -> Result<Self> {
        self.resources.fetch_user(&self.id).await
    }

    pub async fn create_dm(&self) -> Result<ChannelResource> {
        self.rest()
            .create_dm(&self.id)
            .await
            .map(|channel| self.resources.bind(channel))
    }

    pub async fn send(&self, body: &MessageBody) -> Result<MessageResource> {
        self.rest()
            .send_dm(&self.id, body)
            .await
            .map(|message| self.resources.bind(message))
    }
}
