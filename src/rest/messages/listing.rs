use crate::{
    Error, Result,
    model::{Message, limits::MESSAGES_PER_PAGE},
    rest::{
        Method, RestClient, id,
        pagination::{page_limit, page_stream, snowflake_order},
    },
};
use futures_util::Stream;

#[derive(Clone, Copy, Debug)]
pub enum MessageCursor<'a> {
    Before(&'a str),
    After(&'a str),
    Around(&'a str),
}

impl RestClient {
    pub async fn list_messages(
        &self,
        channel: &str,
        cursor: Option<MessageCursor<'_>>,
        limit: Option<u8>,
    ) -> Result<Vec<Message>> {
        let limit = page_limit(limit, MESSAGES_PER_PAGE)?;
        let mut query = Vec::new();
        if let Some(limit) = limit.as_deref() {
            query.push(("limit", limit));
        }
        if let Some(cursor) = cursor {
            query.push(match cursor {
                MessageCursor::Before(value) => ("before", id(value)?),
                MessageCursor::After(value) => ("after", id(value)?),
                MessageCursor::Around(value) => ("around", id(value)?),
            });
        }
        self.request(
            Method::GET,
            &["channels", id(channel)?, "messages"],
            &query,
            None,
        )
        .await
    }

    pub fn iterate_messages<'a>(
        &'a self,
        channel: &'a str,
        cursor: Option<MessageCursor<'a>>,
    ) -> impl Stream<Item = Result<Message>> + 'a {
        let around = matches!(cursor, Some(MessageCursor::Around(_)));
        let (first, ascending) = match cursor {
            Some(MessageCursor::After(id)) => (Some(id.to_owned()), true),
            Some(MessageCursor::Before(id) | MessageCursor::Around(id)) => {
                (Some(id.to_owned()), false)
            }
            None => (None, false),
        };
        page_stream(first, move |cursor| async move {
            if around {
                return Err(Error::Configuration(
                    "Micup message iteration requires a before or after cursor",
                ));
            }
            let query = cursor_kind(cursor.as_deref(), ascending);
            let page = self
                .list_messages(channel, query, Some(MESSAGES_PER_PAGE))
                .await?;
            let full = page.len() >= usize::from(MESSAGES_PER_PAGE);
            let bound = cursor.as_deref().map(snowflake_order).transpose()?;
            let mut keyed = page
                .into_iter()
                .map(|message| Ok((snowflake_order(&message.id)?, message)))
                .collect::<Result<Vec<_>>>()?;
            keyed.sort_by(|a, b| {
                if ascending {
                    a.0.cmp(&b.0)
                } else {
                    b.0.cmp(&a.0)
                }
            });
            keyed.dedup_by_key(|(id, _)| *id);
            keyed.retain(|(key, _)| {
                bound.is_none_or(|bound| {
                    if ascending {
                        *key > bound
                    } else {
                        *key < bound
                    }
                })
            });
            let next = if full {
                keyed.last().map(|(_, message)| message.id.clone())
            } else {
                None
            };
            Ok((
                keyed.into_iter().map(|(_, message)| message).collect(),
                next,
            ))
        })
    }
}

fn cursor_kind(cursor: Option<&str>, ascending: bool) -> Option<MessageCursor<'_>> {
    cursor.map(if ascending {
        MessageCursor::After
    } else {
        MessageCursor::Before
    })
}
