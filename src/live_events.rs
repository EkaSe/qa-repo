//! Bounded wake-up hints. Database/directory state remains authoritative.
#[cfg(feature = "shared-service")]
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
#[cfg(feature = "shared-service")]
use sqlx::{
    PgPool, Postgres, Transaction,
    postgres::{PgListener, PgPoolOptions},
};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::{Semaphore, broadcast, watch};
use uuid::Uuid;

#[cfg(feature = "shared-service")]
const CHANNEL: &str = "qar_run_changed";

#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "shared-service", derive(Serialize, Deserialize))]
pub(crate) struct Changed {
    pub project: Uuid,
    pub run: Uuid,
}

#[cfg(feature = "shared-service")]
pub(crate) async fn notify(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    run: Uuid,
) -> Result<(), sqlx::Error> {
    // PostgreSQL delivers this only on commit, never after rollback.
    let payload = serde_json::to_string(&Changed { project, run }).expect("UUID serialization");
    sqlx::query("SELECT pg_notify($1,$2)")
        .bind(CHANNEL)
        .bind(payload)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

struct Inner {
    sender: broadcast::Sender<Option<Changed>>,
    stop: watch::Sender<bool>,
    task: tokio::task::AbortHandle,
    slots: Arc<Semaphore>,
}
impl Drop for Inner {
    fn drop(&mut self) {
        self.task.abort();
    }
}
#[derive(Clone)]
pub(crate) struct Feed(Arc<Inner>);

impl Feed {
    fn spawn<F>(work: impl FnOnce(broadcast::Sender<Option<Changed>>) -> F + Send + 'static) -> Self
    where
        F: std::future::Future<Output = ()> + Send + 'static,
    {
        let (sender, _) = broadcast::channel(64);
        let (stop, mut stopped) = watch::channel(false);
        let events = sender.clone();
        let task = tokio::spawn(async move {
            tokio::select! { _ = work(events) => (), _ = stopped.changed() => () }
        });
        Self(Arc::new(Inner {
            sender,
            stop,
            task: task.abort_handle(),
            slots: Arc::new(Semaphore::new(64)),
        }))
    }
    #[cfg(feature = "shared-service")]
    pub fn postgres(pool: &PgPool) -> Self {
        let options = (*pool.connect_options()).clone();
        Self::spawn(move |sender| {
            Box::pin(async move {
                // One separate connection, leaving the ordinary request pool available.
                let pool = PgPoolOptions::new()
                    .max_connections(1)
                    .max_lifetime(None)
                    .idle_timeout(None)
                    .connect_lazy_with(options);
                loop {
                    if let Ok(mut listener) = PgListener::connect_with(&pool).await
                        && listener.listen(CHANNEL).await.is_ok()
                    {
                        let _ = sender.send(None); // Listener startup/recovery may have missed writes.
                        loop {
                            match listener.try_recv().await {
                                Ok(Some(message)) => {
                                    if let Ok(changed) =
                                        serde_json::from_str::<Changed>(message.payload())
                                    {
                                        let _ = sender.send(Some(changed));
                                    }
                                }
                                Ok(None) => {
                                    let _ = sender.send(None);
                                } // Reconnected and subscribed again.
                                Err(_) => break,
                            }
                        }
                    }
                    let _ = sender.send(None);
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            })
        })
    }
    pub fn directory(path: PathBuf) -> Self {
        Self::spawn(move |sender| {
            Box::pin(async move {
                let mut previous = None;
                let mut interval = tokio::time::interval(Duration::from_secs(1));
                interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                loop {
                    interval.tick().await;
                    let path = path.clone();
                    let current = tokio::task::spawn_blocking(move || {
                        // CLI saves replace run.json atomically. This observer
                        // emits only a hint; it must never take the writer lock.
                        let root = crate::directory::directory(&path, false)?;
                        let file = root.join("run.json");
                        let metadata = crate::filesystem::inspect(&file)
                            .map_err(|e| crate::portable::error("unsafe_path", e.to_string()))?;
                        if !metadata.is_file() {
                            return Err(crate::portable::error(
                                "unsafe_path",
                                "Expected a regular manifest",
                            ));
                        }
                        let bytes = std::fs::read(file)
                            .map_err(|e| crate::portable::error("local_io", e.to_string()))?;
                        Ok::<_, crate::portable::Error>(Sha256::digest(&bytes).to_vec())
                    })
                    .await;
                    match current {
                        Ok(Ok(hash)) => {
                            if previous.as_ref() != Some(&hash) {
                                let _ = sender.send(None);
                                previous = Some(hash);
                            }
                        }
                        _ => {
                            let _ = sender.send(None);
                        }
                    }
                }
            })
        })
    }
    pub fn subscribe(&self) -> broadcast::Receiver<Option<Changed>> {
        self.0.sender.subscribe()
    }
    pub fn stopping(&self) -> watch::Receiver<bool> {
        self.0.stop.subscribe()
    }
    pub fn shutdown(&self) {
        self.0.stop.send_replace(true);
    }
    pub fn slots(&self) -> Arc<Semaphore> {
        self.0.slots.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn observing_atomic_manifest_changes_never_takes_the_writer_lock() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("run.json"), b"{}").unwrap();
        let _held = crate::directory::lock(&root.path().join(".qar.lock")).unwrap();
        let feed = Feed::directory(root.path().to_owned());
        let mut events = feed.subscribe();
        assert!(
            tokio::time::timeout(Duration::from_secs(2), events.recv())
                .await
                .unwrap()
                .unwrap()
                .is_none()
        );
        feed.shutdown();
    }
}
