use crate::{Error, Event, Result};
use futures_util::{FutureExt, future::BoxFuture};
use std::{future::Future, panic::AssertUnwindSafe, sync::Arc, time::Duration};
use tokio::{task::JoinHandle, time::timeout};

type ErrorReporter = Arc<dyn Fn(&Error, &Event) + Send + Sync>;
type RetryPolicy = Arc<dyn Fn(&Error, &Event) -> bool + Send + Sync>;

#[derive(Clone, Default)]
pub struct SafeHandlerOptions {
    pub timeout: Option<Duration>,
    report: Option<ErrorReporter>,
    retry: Option<RetryPolicy>,
}

impl SafeHandlerOptions {
    pub fn on_error(mut self, report: impl Fn(&Error, &Event) + Send + Sync + 'static) -> Self {
        self.report = Some(Arc::new(report));
        self
    }

    /// Propagates selected failures so a session can resume and replay the event.
    pub fn retry_if(
        mut self,
        retry: impl Fn(&Error, &Event) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.retry = Some(Arc::new(retry));
        self
    }
}

/// Guards a raw event handler against panics, timeouts, and returned errors.
/// By default failures are reported through the optional callback and the event is consumed.
pub fn safe_handler<H, F>(
    handler: H,
    options: SafeHandlerOptions,
) -> impl Fn(Arc<Event>) -> BoxFuture<'static, Result<()>> + Send + Sync
where
    H: Fn(Arc<Event>) -> F + Send + Sync + 'static,
    F: Future<Output = Result<()>> + Send + 'static,
{
    let handler = Arc::new(handler);
    move |event| {
        let options = options.clone();
        let handler = handler.clone();
        Box::pin(async move {
            let result =
                guarded_task(async { handler(event.clone()).await }, options.timeout).await;
            let Err(error) = result else { return Ok(()) };
            if options.retry.is_some_and(|retry| retry(&error, &event)) {
                return Err(error);
            }
            if let Some(report) = options.report {
                let _ = std::panic::catch_unwind(AssertUnwindSafe(|| report(&error, &event)));
            }
            Ok(())
        })
    }
}

/// Runs independent work on the current Tokio runtime. Await the handle for the
/// task result or call `abort` to cancel it.
pub fn background<F>(task: F, limit: Option<Duration>) -> JoinHandle<Result<()>>
where
    F: Future<Output = Result<()>> + Send + 'static,
{
    tokio::spawn(guarded_task(task, limit))
}

pub(crate) async fn guarded_task(
    task: impl Future<Output = Result<()>>,
    limit: Option<Duration>,
) -> Result<()> {
    let recover = AssertUnwindSafe(task).catch_unwind();
    let result = match limit {
        Some(limit) => timeout(limit, recover)
            .await
            .map_err(|_| Error::TaskTimedOut)?,
        None => recover.await,
    };
    result.map_err(|_| Error::TaskPanicked)?
}
