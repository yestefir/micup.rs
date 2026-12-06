use super::id;
use crate::{Error, Result};
use futures_util::{Stream, stream};
use std::{collections::VecDeque, future::Future};

pub(super) fn snowflake_order(value: &str) -> Result<u64> {
    id(value)?
        .parse()
        .map_err(|_| Error::Configuration("Micup ID exceeds the snowflake range"))
}

pub(super) fn page_limit(limit: Option<u8>, maximum: u8) -> Result<Option<String>> {
    limit
        .map(|limit| {
            if (1..=maximum).contains(&limit) {
                Ok(limit.to_string())
            } else {
                Err(Error::Configuration("invalid Micup page limit"))
            }
        })
        .transpose()
}

pub(super) fn page_stream<'a, T: 'a, F, Fut>(
    first: Option<String>,
    fetch: F,
) -> impl Stream<Item = Result<T>> + 'a
where
    F: Fn(Option<String>) -> Fut + Clone + 'a,
    Fut: Future<Output = Result<(Vec<T>, Option<String>)>> + 'a,
{
    stream::try_unfold(
        (Some(first), VecDeque::new()),
        move |(mut cursor, mut items)| {
            let fetch = fetch.clone();
            async move {
                loop {
                    if let Some(item) = items.pop_front() {
                        return Ok(Some((item, (cursor, items))));
                    }
                    let Some(next) = cursor.take() else {
                        return Ok(None);
                    };
                    let (page, next) = fetch(next).await?;
                    cursor = next.map(Some);
                    items = page.into();
                }
            }
        },
    )
}
