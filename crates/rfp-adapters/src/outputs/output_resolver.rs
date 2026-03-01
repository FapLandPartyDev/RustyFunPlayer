use std::{
    io,
    net::{SocketAddr, ToSocketAddrs},
    sync::Arc,
};

#[derive(Clone, Debug)]
pub(crate) struct OutputResolver {
    pending: Arc<tokio::sync::Semaphore>,
}

impl Default for OutputResolver {
    fn default() -> Self {
        Self {
            pending: Arc::new(tokio::sync::Semaphore::new(1)),
        }
    }
}

impl OutputResolver {
    pub(crate) async fn resolve(
        &self,
        endpoint: String,
        protocol: &'static str,
    ) -> io::Result<Vec<SocketAddr>> {
        self.resolve_with(protocol, move || {
            endpoint
                .to_socket_addrs()
                .map(|addresses| addresses.collect())
        })
        .await
    }

    async fn resolve_with<F>(
        &self,
        protocol: &'static str,
        lookup: F,
    ) -> io::Result<Vec<SocketAddr>>
    where
        F: FnOnce() -> io::Result<Vec<SocketAddr>> + Send + 'static,
    {
        // A timeout or canceled caller cannot interrupt getaddrinfo. Retain
        // admission until the native call actually returns.
        let permit = self.pending.clone().try_acquire_owned().map_err(|_| {
            io::Error::new(
                io::ErrorKind::WouldBlock,
                format!("{protocol} endpoint lookup is still pending"),
            )
        })?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            lookup()
        })
        .await
        .map_err(io::Error::other)?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    #[tokio::test]
    async fn canceled_wait_does_not_release_a_running_resolver() -> io::Result<()> {
        let resolver = OutputResolver::default();
        let running = resolver.clone();
        let (started, ready) = tokio::sync::oneshot::channel();
        let (release, unblock) = mpsc::channel();
        let wait = tokio::spawn(async move {
            running
                .resolve_with("UDP", move || {
                    let _ = started.send(());
                    unblock
                        .recv_timeout(Duration::from_secs(3))
                        .map_err(io::Error::other)?;
                    Ok(Vec::new())
                })
                .await
        });
        ready.await.map_err(io::Error::other)?;
        wait.abort();
        assert!(matches!(wait.await, Err(error) if error.is_cancelled()));
        let result = resolver.resolve_with("UDP", || Ok(Vec::new())).await;
        assert!(matches!(result, Err(error) if error.kind() == io::ErrorKind::WouldBlock));

        release.send(()).map_err(io::Error::other)?;
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                match resolver.resolve_with("UDP", || Ok(Vec::new())).await {
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        tokio::task::yield_now().await;
                    }
                    result => return result,
                }
            }
        })
        .await
        .map_err(io::Error::other)??;
        Ok(())
    }
}
