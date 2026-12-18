use anyhow::{anyhow, Result};
use std::sync::Mutex;

pub struct SessionSecret {
    cached: Mutex<Option<Result<String, &'static str>>>,
}

impl SessionSecret {
    pub const fn new() -> Self {
        Self {
            cached: Mutex::new(None),
        }
    }

    pub fn get(&self, read: impl FnOnce() -> Result<String, &'static str>) -> Result<String> {
        // One worker can prompt the OS while other workers wait for that same decision.
        let mut cached = self
            .cached
            .lock()
            .map_err(|_| anyhow!("Không đọc được bộ nhớ phiên"))?;
        cached
            .get_or_insert_with(read)
            .as_ref()
            .cloned()
            .map_err(|message| anyhow!(*message))
    }

    pub fn store(&self, write: impl FnOnce() -> Result<()>, value: &str) -> Result<()> {
        let mut cached = self
            .cached
            .lock()
            .map_err(|_| anyhow!("Không truy cập được bộ nhớ phiên"))?;
        write()?;
        *cached = Some(Ok(value.to_owned()));
        Ok(())
    }

    pub fn retry(&self) {
        if let Ok(mut cached) = self.cached.lock() {
            if matches!(&*cached, Some(Err(_))) {
                *cached = None;
            }
        }
    }
}

#[test]
fn credentials_are_read_once_until_explicit_retry_or_replacement() {
    let secret = SessionSecret::new();
    assert!(secret.get(|| Err("Access was denied")).is_err());
    assert!(secret
        .get(|| panic!("Background sync must not ask again"))
        .is_err());
    secret.retry();
    assert_eq!(
        secret.get(|| Ok("mock-token".into())).unwrap(),
        "mock-token"
    );
    secret.retry();
    assert_eq!(
        secret.get(|| panic!("Reuse successful access")).unwrap(),
        "mock-token"
    );
    assert!(secret
        .store(|| anyhow::bail!("Write failed"), "bad-token")
        .is_err());
    assert_eq!(
        secret
            .get(|| panic!("Failed write must preserve the session"))
            .unwrap(),
        "mock-token"
    );
    secret.store(|| Ok(()), "updated-token").unwrap();
    assert_eq!(
        secret.get(|| panic!("Use the new token")).unwrap(),
        "updated-token"
    );
}

#[test]
fn simultaneous_workers_share_the_keychain_read() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let secret = SessionSecret::new();
    let reads = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                assert_eq!(
                    secret
                        .get(|| {
                            reads.fetch_add(1, Ordering::Relaxed);
                            Ok("mock-token".into())
                        })
                        .unwrap(),
                    "mock-token"
                );
            });
        }
    });
    assert_eq!(reads.load(Ordering::Relaxed), 1);
}
