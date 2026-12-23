//! The synchronous transport verifier records the presented key. Before sending
//! credentials, the async authentication step obtains consent for unpinned hosts.
use data_studio_agent::net::{
    known_hosts::{HostKeyVerifier, KnownHosts},
    route::HostPort,
    russh::keys::{HashAlg, PublicKey},
    NetError,
};
use std::{collections::HashMap, path::PathBuf, sync::Mutex};

pub(crate) struct Trust {
    known: KnownHosts,
    seen: Mutex<HashMap<HostPort, PublicKey>>,
}

impl Trust {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            known: KnownHosts::new(path),
            seen: Mutex::default(),
        }
    }

    pub(crate) async fn confirm<F, Fut>(&self, address: &HostPort, ask: F) -> Result<(), NetError>
    where
        F: FnOnce(String) -> Fut,
        Fut: std::future::Future<Output = Result<(), String>>,
    {
        let key = self
            .seen
            .lock()
            .unwrap()
            .get(address)
            .cloned()
            .ok_or_else(|| NetError::HostTrust("Missing SSH server key".into()))?;
        let fingerprint = key.fingerprint(HashAlg::Sha256).to_string();
        match self.known.fingerprint(address)? {
            Some(saved) if saved == fingerprint => return Ok(()),
            Some(_) => return Err(NetError::HostKeyChanged(address.to_string())),
            None => ask(fingerprint).await.map_err(NetError::Authentication)?,
        }
        // Atomically reject any different key pinned during the prompt.
        self.known.verify(address, &key)
    }
}

impl HostKeyVerifier for Trust {
    fn verify(&self, address: &HostPort, key: &PublicKey) -> Result<(), NetError> {
        let mut seen = self.seen.lock().unwrap();
        if self
            .known
            .fingerprint(address)?
            .is_some_and(|saved| saved != key.fingerprint(HashAlg::Sha256).to_string())
            || seen
                .get(address)
                .is_some_and(|previous| previous.key_data() != key.key_data())
        {
            return Err(NetError::HostKeyChanged(address.to_string()));
        }
        seen.insert(address.clone(), key.clone());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use data_studio_agent::net::russh::keys::{Algorithm, PrivateKey};
    fn key() -> PublicKey {
        PrivateKey::random(
            &mut data_studio_agent::net::russh::keys::key::safe_rng(),
            Algorithm::Ed25519,
        )
        .unwrap()
        .public_key()
        .clone()
    }

    #[tokio::test]
    async fn each_hop_requires_consent_and_cancellation_never_pins() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("known_hosts");
        let trust = Trust::new(path.clone());
        let first = HostPort::new("jump.test", 22);
        let last = HostPort::new("target.test", 2222);
        let key = key();
        assert!(trust.confirm(&first, |_| async { Ok(()) }).await.is_err());
        trust.verify(&first, &key).unwrap();
        assert!(trust
            .confirm(&first, |_| async { Err("cancelled".into()) })
            .await
            .is_err());
        assert!(trust.known.fingerprint(&first).unwrap().is_none());
        let expected = key.fingerprint(HashAlg::Sha256).to_string();
        trust
            .confirm(&first, |fp| async move {
                assert_eq!(fp, expected);
                Ok(())
            })
            .await
            .unwrap();
        trust.verify(&last, &key).unwrap();
        assert!(trust
            .confirm(&last, |_| async { Err("cancelled".into()) })
            .await
            .is_err());
        let next = Trust::new(path);
        next.verify(&first, &key).unwrap();
        next.confirm(&first, |_| async { panic!("already approved") })
            .await
            .unwrap();
        assert!(matches!(
            next.verify(&first, &self::key()),
            Err(NetError::HostKeyChanged(_))
        ));
    }

    #[tokio::test]
    async fn simultaneous_first_connections_cannot_replace_a_pin() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("known_hosts");
        let address = HostPort::new("server.test", 22);
        let trust = Trust::new(path.clone());
        trust.verify(&address, &key()).unwrap();
        let concurrent = KnownHosts::new(path);
        let result = trust
            .confirm(&address, |_| async {
                concurrent.verify(&address, &key()).unwrap();
                Ok(())
            })
            .await;
        assert!(matches!(result, Err(NetError::HostKeyChanged(_))));
    }
}
