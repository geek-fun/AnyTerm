//! RFB RSA-AES, including the 256-bit, login-only and two-step security types.
//! The exchange uses a fresh client key per connection. Credentials are sent
//! after both the server proof and the stored fingerprint have been checked.
use super::{approve, invalid, security, AppHandle, RsaMode, Stream, Target};
use aes::{Aes128, Aes256};
use eax::{
    aead::{Aead, KeyInit, Payload},
    Eax,
};
use rsa::{traits::PublicKeyParts, BoxedUint, PrivateKey, PublicKey};
use sha2::{Digest, Sha256};
use std::io::{Error, Result};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use zeroize::Zeroizing;

fn failed() -> Error {
    Error::other("VNC_RSA")
}

fn digest(size: usize, first: &[u8], second: &[u8]) -> Vec<u8> {
    if size == 16 {
        sha1::Sha1::new()
            .chain_update(first)
            .chain_update(second)
            .finalize()
            .to_vec()
    } else {
        Sha256::new()
            .chain_update(first)
            .chain_update(second)
            .finalize()
            .to_vec()
    }
}

struct Cipher {
    key: Zeroizing<Vec<u8>>,
    counter: u128,
}

impl Cipher {
    fn new(first: &[u8], second: &[u8]) -> Self {
        let mut key = Zeroizing::new(digest(first.len(), first, second));
        key.truncate(first.len());
        Self { key, counter: 0 }
    }

    fn process(&mut self, bytes: &[u8], aad: &[u8], encrypt: bool) -> Result<Vec<u8>> {
        let index = self.counter.to_le_bytes();
        self.counter = self.counter.checked_add(1).ok_or_else(failed)?;
        let data = Payload { msg: bytes, aad };
        macro_rules! crypt {
            ($aes:ty) => {{
                let cipher = Eax::<$aes>::new_from_slice(&self.key).map_err(|_| failed())?;
                if encrypt {
                    cipher.encrypt(&index.into(), data)
                } else {
                    cipher.decrypt(&index.into(), data)
                }
            }};
        }
        if self.key.len() == 16 {
            crypt!(Aes128)
        } else {
            crypt!(Aes256)
        }
        .map_err(|_| failed())
    }

    async fn send(&mut self, io: &mut (impl AsyncWrite + Unpin), clear: &[u8]) -> Result<()> {
        let size = u16::try_from(clear.len())
            .map_err(|_| invalid())?
            .to_be_bytes();
        let bytes = self.process(clear, &size, true)?;
        io.write_all(&size).await?;
        io.write_all(&bytes).await
    }
    async fn read(&mut self, io: &mut (impl AsyncRead + Unpin)) -> Result<Vec<u8>> {
        let size = io.read_u16().await?;
        let mut bytes = vec![0; usize::from(size) + 16];
        io.read_exact(&mut bytes).await?;
        self.process(&bytes, &size.to_be_bytes(), false)
    }
}

fn encrypted(io: Stream, mut incoming: Cipher, mut outgoing: Cipher) -> Stream {
    // Encrypted records and RFB messages have independent boundaries.
    let (client, pipe) = tokio::io::duplex(128 * 1024);
    tokio::spawn(async move {
        let (mut reader, mut writer) = tokio::io::split(io);
        let (mut local, mut remote) = tokio::io::split(pipe);
        let receive = async {
            while let Ok(data) = incoming.read(&mut reader).await {
                if remote.write_all(&data).await.is_err() {
                    break;
                }
            }
        };
        let send = async {
            let mut data = vec![0; 16 * 1024];
            loop {
                let n = local.read(&mut data).await?;
                if n == 0 {
                    return Ok::<(), Error>(());
                }
                outgoing.send(&mut writer, &data[..n]).await?;
            }
        };
        tokio::select! { _ = receive => (), _ = send => () }
    });
    Box::new(client)
}

fn public_bytes(key: &PrivateKey) -> Vec<u8> {
    let mut bytes = ((key.size() * 8) as u32).to_be_bytes().to_vec();
    bytes.extend_from_slice(&key.n().to_be_bytes());
    let exponent = key.e().to_be_bytes();
    bytes.resize(4 + 2 * key.size() - exponent.len(), 0);
    bytes.extend_from_slice(&exponent);
    bytes
}

fn random(size: usize) -> Result<Zeroizing<Vec<u8>>> {
    let mut bytes = Zeroizing::new(vec![0; size]);
    getrandom::fill(&mut bytes).map_err(|_| failed())?;
    Ok(bytes)
}

async fn exchange(io: &mut Stream, size: usize) -> Result<(Cipher, Cipher, String)> {
    let bits = io.read_u32().await?;
    if !(2048..=4096).contains(&bits) || bits % 8 != 0 {
        return Err(failed());
    }
    let len = bits as usize / 8;
    let mut server = bits.to_be_bytes().to_vec();
    server.resize(4 + len * 2, 0);
    io.read_exact(&mut server[4..]).await?;
    let key = PublicKey::new(
        BoxedUint::from_be_slice_vartime(&server[4..4 + len]),
        BoxedUint::from_be_slice_vartime(&server[4 + len..]),
    )
    .map_err(|_| failed())?;
    let private = tokio::task::spawn_blocking(|| PrivateKey::new(&mut rand::rng(), 2048))
        .await
        .map_err(|_| failed())?
        .map_err(|_| failed())?;
    let client = public_bytes(&private);
    io.write_all(&client).await?;
    let local = random(size)?;
    let cipher = key.pkcs1v15_encrypt(&local).map_err(|_| failed())?;
    io.write_u16(cipher.len() as u16).await?;
    io.write_all(&cipher).await?;
    if usize::from(io.read_u16().await?) != private.size() {
        return Err(failed());
    }
    let mut data = vec![0; private.size()];
    io.read_exact(&mut data).await?;
    let peer = Zeroizing::new(private.pkcs1v15_decrypt(&data).map_err(|_| failed())?);
    if peer.len() != size {
        return Err(failed());
    }
    let mut incoming = Cipher::new(&local, &peer);
    let mut outgoing = Cipher::new(&peer, &local);
    outgoing.send(io, &digest(size, &client, &server)).await?;
    if incoming.read(io).await? != digest(size, &server, &client) {
        return Err(failed());
    }
    Ok((
        incoming,
        outgoing,
        data_encoding::HEXUPPER.encode(&Sha256::digest(&server)),
    ))
}

pub(super) async fn connect(
    app: AppHandle,
    io: Stream,
    endpoint: String,
    target: &Target,
) -> Result<(Stream, String)> {
    login(
        io,
        &target.profile.username,
        &target.password,
        target.profile.preferences.rsa == RsaMode::LoginOnly,
        async |pin| approve(app, endpoint, Some(pin), target.trust.clone()).await,
    )
    .await
}

async fn login(
    mut io: Stream,
    user: &str,
    password: &str,
    login_only: bool,
    verify: impl AsyncFnOnce(&str) -> Result<()>,
) -> Result<(Stream, String)> {
    if security::banner(&mut io).await? < 7 {
        return Err(failed());
    }
    let mut offered = vec![0; io.read_u8().await? as usize];
    io.read_exact(&mut offered).await?;
    let choices: &[u8] = if login_only {
        &[130, 6]
    } else {
        &[133, 129, 13, 5]
    };
    let method = choices
        .iter()
        .copied()
        .find(|n| offered.contains(n))
        .ok_or_else(failed)?;
    io.write_u8(method).await?;
    let size = if method >= 128 { 32 } else { 16 };
    let (mut incoming, mut outgoing, pin) = exchange(&mut io, size).await?;
    verify(&pin).await?;
    let username = match incoming.read(&mut io).await?.as_slice() {
        [1] if !user.is_empty() => user.as_bytes(),
        [1] => return Err(Error::other("VNC_USER")),
        [2] => &[][..],
        _ => return Err(failed()),
    };
    let mut credentials = Zeroizing::new(Vec::new());
    for field in [username, password.as_bytes()] {
        credentials.push(u8::try_from(field.len()).map_err(|_| Error::other("VNC_RSA_LENGTH"))?);
        credentials.extend_from_slice(field);
    }
    outgoing.send(&mut io, &credentials).await?;
    if matches!(method, 13 | 133) {
        let local = random(size)?;
        outgoing.send(&mut io, &local).await?;
        let peer = Zeroizing::new(incoming.read(&mut io).await?);
        if peer.len() != size {
            return Err(failed());
        }
        incoming = Cipher::new(&local, &peer);
        outgoing = Cipher::new(&peer, &local);
    }
    if !login_only {
        io = encrypted(io, incoming, outgoing);
    }
    if io.read_u32().await? != 0 {
        return Err(Error::other("VNC_AUTH"));
    }
    io.write_u8(1).await?;
    Ok((io, pin))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn record_boundaries_and_integrity() {
        for length in [16, 32] {
            let key = vec![7u8; length];
            let mut outgoing = Cipher::new(&key, &key);
            let mut incoming = Cipher::new(&key, &key);
            let mut wire = vec![];
            outgoing.send(&mut wire, b"hello").await.unwrap();
            outgoing.send(&mut wire, b"world").await.unwrap();
            *wire.last_mut().unwrap() ^= 1;
            let mut bytes = wire.as_slice();
            assert_eq!(incoming.read(&mut bytes).await.unwrap(), b"hello");
            assert!(incoming.read(&mut bytes).await.is_err());
        }
    }

    #[tokio::test]
    async fn encrypted_mode_rejects_login_only_and_classic_offers() {
        let (client, mut server) = tokio::io::duplex(64);
        server
            .write_all(b"RFB 004.001\n\x04\x01\x02\x06\x82")
            .await
            .unwrap();
        let result = login(
            Box::new(client),
            "user",
            "password",
            false,
            async |_| panic!(),
        )
        .await;
        assert_eq!(result.err().unwrap().to_string(), "VNC_RSA");
    }

    #[tokio::test]
    #[ignore = "requires an isolated RSA-AES RFB fixture"]
    async fn real_rsa_aes() {
        let port: u16 = std::env::var("ANYTERM_TEST_RA_PORT")
            .unwrap()
            .parse()
            .unwrap();
        let socket = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let login_only = std::env::var_os("ANYTERM_TEST_RA_LOGIN_ONLY").is_some();
        let (mut io, _) = tokio::time::timeout(
            crate::CONNECT_TIMEOUT,
            login(
                Box::new(socket),
                "fixture",
                "testpassword",
                login_only,
                async |pin| {
                    assert_eq!(pin, std::env::var("ANYTERM_TEST_RA_PIN").unwrap());
                    Ok(())
                },
            ),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(io.read_u16().await.unwrap(), 1280);
        assert_eq!(io.read_u16().await.unwrap(), 800);
    }
}
