//! The consents for external AI providers (CFA4-AG-UI-INTEGRATION-001 F6, ADR 0027):
//! `ai.provider_consent`. A consent is revoked, never deleted. No key and no content is stored.
//! Giving and withdrawing one is a `human_only` engine command; this only keeps what it decided.

use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::Duration;

use crate::{Store, StoreConfig, StoreError};

/// A call that gets no answer in this time fails.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(3);
/// Consents read at most.
pub const MAX_CONSENTS: i64 = 4096;
const QUEUE: usize = 8;

/// One consent as stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsentRow {
    /// A UUID.
    pub project: String,
    pub endpoint: String,
    pub destination: String,
    /// `user_text` or `project_text`; the schema refuses anything else.
    pub data: String,
}

impl Store {
    /// Keeps a consent; false when the same one is already in force.
    pub async fn grant_consent(&self, c: &ConsentRow, granted_by: &str) -> Result<bool, StoreError> {
        let client = self.client().await?;
        let n = client
            .execute(
                "INSERT INTO ai.provider_consent (project_uuid, endpoint, destination, data, granted_by) \
                 SELECT $1::text::uuid, $2, $3, $4, $5 WHERE (SELECT count(*) FROM ai.provider_consent WHERE revoked_at IS NULL) < $6 \
                 ON CONFLICT (project_uuid, endpoint, destination, data) WHERE revoked_at IS NULL DO NOTHING",
                &[&c.project, &c.endpoint, &c.destination, &c.data, &granted_by, &MAX_CONSENTS],
            )
            .await
            .map_err(StoreError::query)?;
        Ok(n == 1)
    }

    /// Withdraws a consent; true when it was in force.
    pub async fn revoke_consent(&self, c: &ConsentRow) -> Result<bool, StoreError> {
        let client = self.client().await?;
        let n = client
            .execute(
                "UPDATE ai.provider_consent SET revoked_at = now() \
                 WHERE project_uuid = $1::text::uuid AND endpoint = $2 AND destination = $3 AND data = $4 AND revoked_at IS NULL",
                &[&c.project, &c.endpoint, &c.destination, &c.data],
            )
            .await
            .map_err(StoreError::query)?;
        Ok(n > 0)
    }

    /// The consents in force of one project.
    pub async fn consents(&self, project: &str) -> Result<Vec<ConsentRow>, StoreError> {
        let client = self.client().await?;
        let rows = client
            .query(
                "SELECT endpoint, destination, data FROM ai.provider_consent \
                 WHERE project_uuid = $1::text::uuid AND revoked_at IS NULL ORDER BY consent_id LIMIT $2",
                &[&project, &MAX_CONSENTS],
            )
            .await
            .map_err(StoreError::query)?;
        rows.iter()
            .map(|row| {
                Ok(ConsentRow {
                    project: project.to_owned(),
                    endpoint: row.try_get(0).map_err(StoreError::query)?,
                    destination: row.try_get(1).map_err(StoreError::query)?,
                    data: row.try_get(2).map_err(StoreError::query)?,
                })
            })
            .collect()
    }
}

enum Request {
    Grant(ConsentRow, String),
    Revoke(ConsentRow),
    List(String),
}

enum Answer {
    Changed(bool),
    Rows(Vec<ConsentRow>),
}

type Call = (Request, SyncSender<Result<Answer, StoreError>>);

/// Blocking access from the engine: one thread owns the connection.
pub struct StoreProviders {
    tx: SyncSender<Call>,
}

impl StoreProviders {
    /// Connect and start the thread; waits at most `startup`.
    pub fn start(config: StoreConfig, startup: Duration) -> Result<StoreProviders, StoreError> {
        let (tx, rx) = sync_channel::<Call>(QUEUE);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), StoreError>>();
        std::thread::Builder::new()
            .name("cfa4-ai-consents".into())
            .spawn(move || {
                // the thread must never take the process down
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| serve(config, rx, ready_tx)));
            })
            .map_err(StoreError::unavailable)?;
        match ready_rx.recv_timeout(startup) {
            Ok(Ok(())) => Ok(StoreProviders { tx }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(StoreError::unavailable(std::io::Error::new(std::io::ErrorKind::TimedOut, "the consent store did not start"))),
        }
    }

    pub fn grant(&self, consent: ConsentRow, by: &str) -> Result<bool, String> {
        self.changed(Request::Grant(consent, by.to_owned()))
    }

    pub fn revoke(&self, consent: ConsentRow) -> Result<bool, String> {
        self.changed(Request::Revoke(consent))
    }

    pub fn list(&self, project: &str) -> Result<Vec<ConsentRow>, String> {
        match self.call(Request::List(project.to_owned()))? {
            Answer::Rows(rows) => Ok(rows),
            Answer::Changed(_) => Err("unexpected answer".into()),
        }
    }

    fn changed(&self, request: Request) -> Result<bool, String> {
        match self.call(request)? {
            Answer::Changed(changed) => Ok(changed),
            Answer::Rows(_) => Err("unexpected answer".into()),
        }
    }

    fn call(&self, request: Request) -> Result<Answer, String> {
        let (reply_tx, reply_rx) = sync_channel(1);
        self.tx.try_send((request, reply_tx)).map_err(|_| "the consent store is busy or stopped".to_owned())?;
        match reply_rx.recv_timeout(CALL_TIMEOUT) {
            Ok(r) => r.map_err(|e| e.to_string()),
            Err(RecvTimeoutError::Timeout) => Err("the database did not answer in time".into()),
            Err(RecvTimeoutError::Disconnected) => Err("the consent store stopped".into()),
        }
    }
}

fn serve(config: StoreConfig, rx: Receiver<Call>, ready: std::sync::mpsc::Sender<Result<(), StoreError>>) {
    let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            let _ = ready.send(Err(StoreError::unavailable(e)));
            return;
        }
    };
    let opened = rt.block_on(async {
        let store = Store::connect(&config).await?;
        store.migrate().await?;
        Ok::<_, StoreError>(store)
    });
    let store = match opened {
        Ok(store) => {
            let _ = ready.send(Ok(()));
            store
        }
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    for (request, reply) in rx {
        let answer = rt.block_on(async {
            Ok::<_, StoreError>(match &request {
                Request::Grant(c, by) => Answer::Changed(store.grant_consent(c, by).await?),
                Request::Revoke(c) => Answer::Changed(store.revoke_consent(c).await?),
                Request::List(project) => Answer::Rows(store.consents(project).await?),
            })
        });
        let _ = reply.send(answer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdb::setup;

    #[tokio::test]
    async fn a_consent_is_revoked_not_deleted() {
        let Some((_db, store)) = setup().await else { return };
        let consent = ConsentRow {
            project: "0190a000-0000-7000-8000-000000000001".into(),
            endpoint: "cloud".into(),
            destination: "https://api.example:443/v1".into(),
            data: "user_text".into(),
        };
        assert!(store.grant_consent(&consent, "user").await.expect("grant"));
        assert!(!store.grant_consent(&consent, "user").await.expect("in force already"));
        assert!(store.grant_consent(&ConsentRow { data: "private".into(), ..consent.clone() }, "user").await.is_err());
        assert_eq!(store.consents(&consent.project).await.expect("list"), vec![consent.clone()]);
        assert!(store.revoke_consent(&consent).await.expect("revoke"));
        assert!(!store.revoke_consent(&consent).await.expect("gone"));
        assert!(store.consents(&consent.project).await.expect("list").is_empty());
        assert!(store.grant_consent(&consent, "user").await.expect("again"));
    }
}
