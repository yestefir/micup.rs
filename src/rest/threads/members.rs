use crate::{
    Result,
    model::ThreadMember,
    rest::{
        Method, RestClient, checked_limit, guilds::next_snowflake_cursor, id,
        pagination::page_stream, query_pairs,
    },
};
use futures_util::Stream;

impl RestClient {
    pub async fn join_thread(&self, thread: &str) -> Result<()> {
        self.thread_membership(Method::PUT, thread, "@me").await
    }

    pub async fn leave_thread(&self, thread: &str) -> Result<()> {
        self.thread_membership(Method::DELETE, thread, "@me").await
    }

    pub async fn add_thread_member(&self, thread: &str, user: &str) -> Result<()> {
        self.thread_membership(Method::PUT, thread, id(user)?).await
    }

    pub async fn remove_thread_member(&self, thread: &str, user: &str) -> Result<()> {
        self.thread_membership(Method::DELETE, thread, id(user)?)
            .await
    }

    async fn thread_membership(&self, method: Method, thread: &str, target: &str) -> Result<()> {
        self.audited_empty(
            method,
            &["channels", id(thread)?, "thread-members", target],
            None,
            None,
        )
        .await
    }

    pub async fn get_thread_member(
        &self,
        thread: &str,
        user: &str,
        with_member: bool,
    ) -> Result<ThreadMember> {
        let query = query_pairs([("with_member", with_member.then_some("true"))]);
        self.request(
            Method::GET,
            &["channels", id(thread)?, "thread-members", id(user)?],
            &query,
            None,
        )
        .await
    }

    pub async fn list_thread_members(
        &self,
        thread: &str,
        with_member: bool,
        after: Option<&str>,
        limit: Option<u16>,
    ) -> Result<Vec<ThreadMember>> {
        let limit = checked_limit(limit, 100)?;
        let query = query_pairs([
            ("with_member", with_member.then_some("true")),
            ("after", after.map(id).transpose()?),
            ("limit", limit.as_deref()),
        ]);
        self.request(
            Method::GET,
            &["channels", id(thread)?, "thread-members"],
            &query,
            None,
        )
        .await
    }

    pub fn iterate_thread_members<'a>(
        &'a self,
        thread: &'a str,
        with_member: bool,
    ) -> impl Stream<Item = Result<ThreadMember>> + 'a {
        page_stream(None, move |after| async move {
            let members = self
                .list_thread_members(thread, with_member, after.as_deref(), Some(100))
                .await?;
            let last = if members.len() >= 100 {
                members.iter().rev().find_map(|member| {
                    member.user_id.as_deref().or_else(|| {
                        member
                            .member
                            .as_ref()?
                            .user
                            .as_ref()
                            .map(|user| user.id.as_str())
                    })
                })
            } else {
                None
            };
            let next = next_snowflake_cursor(last, after.as_deref(), true)?;
            Ok((members, next))
        })
    }
}
