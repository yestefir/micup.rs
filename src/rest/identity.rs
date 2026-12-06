use super::{Method, RequestOptions, RestClient, id, query_pairs};
use crate::{
    Result,
    model::{Application, PublicApplication, User, UserProfile},
};

#[derive(Clone, Copy, Debug, Default)]
pub struct UserProfileQuery<'a> {
    pub guild_id: Option<&'a str>,
    pub with_mutual_friends: bool,
    pub with_mutual_guilds: bool,
}

impl RestClient {
    pub async fn get_user(&self, user: &str) -> Result<User> {
        self.request(Method::GET, &["users", id(user)?], &[], None)
            .await
    }

    pub async fn user_profile(
        &self,
        user: &str,
        options: UserProfileQuery<'_>,
    ) -> Result<UserProfile> {
        let query = query_pairs([
            ("guild_id", options.guild_id.map(id).transpose()?),
            (
                "with_mutual_friends",
                options.with_mutual_friends.then_some("true"),
            ),
            (
                "with_mutual_guilds",
                options.with_mutual_guilds.then_some("true"),
            ),
        ]);
        self.request(Method::GET, &["users", id(user)?, "profile"], &query, None)
            .await
    }
    pub async fn current_user(&self) -> Result<User> {
        self.request(Method::GET, &["users", "@me"], &[], None)
            .await
    }

    pub async fn current_application(&self) -> Result<Application> {
        self.request(Method::GET, &["applications", "@me"], &[], None)
            .await
    }

    pub async fn public_application(&self, application: &str) -> Result<PublicApplication> {
        self.request_with(
            Method::GET,
            &["oauth2", "applications", id(application)?, "public"],
            None,
            RequestOptions {
                anonymous: true,
                ..RequestOptions::default()
            },
        )
        .await
    }
}
