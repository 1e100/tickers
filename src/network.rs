use anyhow::{Context, Result};
use std::future::Future;
use tokio::{runtime::Runtime, task::AbortHandle};

/// Runs native HTTP futures on Tokio while GPUI awaits their results.
pub(crate) struct Network(Option<Runtime>);

impl Network {
    pub(crate) fn new() -> Result<Self> {
        Ok(Self(Some(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("tickers-network")
                .enable_all()
                .build()?,
        )))
    }

    pub(crate) fn spawn<T: Send + 'static>(
        &self,
        work: impl Future<Output = Result<T>> + Send + 'static,
    ) -> impl Future<Output = Result<T>> + Send + 'static {
        let task = self.0.as_ref().expect("network runtime").spawn(work);
        // Construct outside the future so dropping even an unpolled request
        // cancels its Tokio task. Dropping JoinHandle alone would detach it.
        let cancel = CancelOnDrop(task.abort_handle());
        async move {
            let _cancel = cancel;
            task.await.context("network task failed")?
        }
    }
}

struct CancelOnDrop(AbortHandle);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Drop for Network {
    fn drop(&mut self) {
        if let Some(runtime) = self.0.take() {
            // Window teardown must not block the UI waiting for network work.
            runtime.shutdown_background();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    struct NotifyDrop(mpsc::Sender<()>);

    impl Drop for NotifyDrop {
        fn drop(&mut self) {
            let _ = self.0.send(());
        }
    }

    #[test]
    fn dropping_unpolled_request_cancels_running_work() {
        let network = Network::new().unwrap();
        let (started, start) = mpsc::channel();
        let (dropped, drop_notice) = mpsc::channel();
        let request = network.spawn(async move {
            let _guard = NotifyDrop(dropped);
            started.send(()).unwrap();
            std::future::pending::<Result<()>>().await
        });
        start.recv_timeout(Duration::from_secs(2)).unwrap();
        drop(request);
        drop_notice.recv_timeout(Duration::from_secs(2)).unwrap();
    }

    #[test]
    fn forwards_results_and_errors_to_caller() {
        let network = Network::new().unwrap();
        let runtime = network.0.as_ref().unwrap();
        assert_eq!(
            runtime.block_on(network.spawn(async { Ok(42) })).unwrap(),
            42
        );
        let error = runtime
            .block_on(network.spawn(async { Err::<(), _>(anyhow::anyhow!("request failed")) }))
            .unwrap_err();
        assert_eq!(error.to_string(), "request failed");
    }
}
