use super::{connect_hop, ssh_auth, ForwardingHandler};
use crate::ssh::forwarding::{self, Mode, RemoteRoutes, Rule};
use russh::{
    client::Handle,
    keys::{key::safe_rng, Algorithm, PrivateKey},
    server::{self, Auth, Server},
    Channel,
};
use std::{collections::HashMap, net::SocketAddr, path::Path, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    task::{JoinHandle, JoinSet},
    time::timeout,
};

struct Fixture {
    password: &'static str,
    forwards: HashMap<SocketAddr, JoinHandle<()>>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for task in self.forwards.values() {
            task.abort();
        }
    }
}

impl Server for Fixture {
    type Handler = Self;

    fn new_client(&mut self, _: Option<SocketAddr>) -> Self {
        Self {
            password: self.password,
            forwards: HashMap::new(),
        }
    }
}

impl server::Handler for Fixture {
    type Error = russh::Error;

    async fn auth_password(&mut self, _: &str, password: &str) -> Result<Auth, Self::Error> {
        Ok(if password == self.password {
            Auth::Accept
        } else {
            Auth::reject()
        })
    }

    async fn channel_open_direct_tcpip(
        &mut self,
        channel: Channel<server::Msg>,
        host: &str,
        port: u32,
        _: &str,
        _: u32,
        reply: server::ChannelOpenHandle,
        _: &mut server::Session,
    ) -> Result<(), Self::Error> {
        let addr = SocketAddr::new(host.parse().unwrap(), port.try_into().unwrap());
        assert!(addr.ip().is_loopback());
        if let Ok(mut socket) = TcpStream::connect(addr).await {
            reply.accept().await;
            tokio::spawn(async move {
                let mut channel = channel.into_stream();
                let _ = tokio::io::copy_bidirectional(&mut socket, &mut channel).await;
            });
        }
        Ok(())
    }

    async fn tcpip_forward(
        &mut self,
        address: &str,
        port: &mut u32,
        session: &mut server::Session,
    ) -> Result<bool, Self::Error> {
        let Ok(listener) = TcpListener::bind((address, *port as u16)).await else {
            return Ok(false);
        };
        let addr = listener.local_addr().unwrap();
        *port = addr.port().into();
        let ssh = session.handle();
        self.forwards.insert(addr, tokio::spawn(async move {
            let mut clients = JoinSet::new();
            loop {
                tokio::select! {
                    _ = clients.join_next(), if !clients.is_empty() => {}
                    Ok((mut socket, peer)) = listener.accept() => {
                        let ssh = ssh.clone();
                        clients.spawn(async move {
                            let Ok(channel) = ssh.channel_open_forwarded_tcpip(
                                addr.ip().to_string(), addr.port().into(),
                                peer.ip().to_string(), peer.port().into(),
                            ).await else { return };
                            let mut channel = channel.into_stream();
                            let _ = tokio::io::copy_bidirectional(&mut socket, &mut channel).await;
                        });
                    }
                }
            }
        }));
        Ok(true)
    }

    async fn cancel_tcpip_forward(
        &mut self,
        address: &str,
        port: u32,
        _: &mut server::Session,
    ) -> Result<bool, Self::Error> {
        let addr = SocketAddr::new(address.parse().unwrap(), port.try_into().unwrap());
        let Some(task) = self.forwards.remove(&addr) else {
            return Ok(false);
        };
        task.abort();
        let _ = task.await;
        Ok(true)
    }
}

async fn server(password: &'static str) -> u16 {
    let mut fixture = Fixture {
        password,
        forwards: HashMap::new(),
    };
    let config = Arc::new(server::Config {
        keys: vec![PrivateKey::random(&mut safe_rng(), Algorithm::Ed25519).unwrap()],
        auth_rejection_time: Duration::ZERO,
        ..Default::default()
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { fixture.run_on_socket(config, &listener).await });
    port
}

async fn hop(
    known: &Path,
    port: u16,
    via: Option<&Handle<ForwardingHandler>>,
    routes: RemoteRoutes,
) -> Result<Handle<ForwardingHandler>, String> {
    connect_hop(known.to_owned(), "127.0.0.1", port, None, routes, via).await
}

async fn exchange(stream: &mut TcpStream, payload: &[u8]) {
    stream.write_all(payload).await.unwrap();
    let mut reply = vec![0; payload.len()];
    stream.read_exact(&mut reply).await.unwrap();
    assert_eq!(reply, payload);
}

#[tokio::test]
async fn forwards_all_four_modes_and_releases_listeners() {
    timeout(Duration::from_secs(15), async {
        let echo = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let echo_addr = echo.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((socket, _)) = echo.accept().await {
                tokio::spawn(async move {
                    let (mut read, mut write) = socket.into_split();
                    tokio::io::copy(&mut read, &mut write).await.unwrap();
                });
            }
        });
        let ssh_port = server("final server").await;
        let temp = tempfile::tempdir().unwrap();
        let known = temp.path().join("known_hosts");
        let routes = RemoteRoutes::default();
        let mut ssh = hop(&known, ssh_port, None, routes.clone()).await.unwrap();
        ssh_auth::password(&mut ssh, "fixture", "final server".to_owned().into())
            .await
            .unwrap();
        let ssh = Arc::new(ssh);
        for mode in [Mode::Local, Mode::Remote, Mode::Socks5, Mode::HttpConnect] {
            let rule = |bind| Rule {
                mode,
                listen: bind,
                target: Some(("127.0.0.1".into(), echo_addr.port())),
            };
            let mut tunnel = forwarding::start(
                ssh.clone(),
                routes.clone(),
                rule("127.0.0.1:0".parse().unwrap()),
            )
            .await
            .unwrap();
            let duplicate =
                forwarding::start(ssh.clone(), routes.clone(), rule(tunnel.listen)).await;
            let Err(error) = duplicate else {
                panic!("accepted a duplicate {mode:?} listener")
            };
            assert!(error.starts_with(if mode == Mode::Remote {
                "FORWARD_REMOTE_BIND"
            } else {
                "FORWARD_PORT_IN_USE"
            }));
            let mut stream = TcpStream::connect(tunnel.listen).await.unwrap();
            match mode {
                Mode::Socks5 => {
                    stream.write_all(&[5, 1, 0]).await.unwrap();
                    let mut reply = [0; 2];
                    stream.read_exact(&mut reply).await.unwrap();
                    assert_eq!(reply, [5, 0]);
                    let mut request = vec![5, 1, 0, 1, 127, 0, 0, 1];
                    request.extend_from_slice(&echo_addr.port().to_be_bytes());
                    stream.write_all(&request).await.unwrap();
                    let mut reply = [0; 10];
                    stream.read_exact(&mut reply).await.unwrap();
                    assert_eq!(reply[..2], [5, 0]);
                }
                Mode::HttpConnect => {
                    // Payload can arrive in the same read as the CONNECT headers.
                    stream
                        .write_all(format!("CONNECT {echo_addr} HTTP/1.1\r\n\r\nearly").as_bytes())
                        .await
                        .unwrap();
                    let mut reply =
                        vec![0; b"HTTP/1.1 200 Connection established\r\n\r\nearly".len()];
                    stream.read_exact(&mut reply).await.unwrap();
                    assert_eq!(reply, b"HTTP/1.1 200 Connection established\r\n\r\nearly");
                }
                _ => {}
            }
            exchange(&mut stream, b"forwarded").await;
            assert!(tunnel.traffic().bytes >= 18);
            tunnel.stop(&ssh).await.unwrap();
            assert!(TcpStream::connect(tunnel.listen).await.is_err());
            assert!(
                !matches!(stream.read_u8().await, Ok(_)),
                "{mode:?} left a connection open"
            );
        }
    })
    .await
    .expect("forwarding timed out");
}

#[tokio::test]
async fn authenticates_and_pins_each_endpoint_in_a_two_jump_chain() {
    timeout(Duration::from_secs(15), async {
        let ports = [
            server("first").await,
            server("second").await,
            server("target").await,
        ];
        let temp = tempfile::tempdir().unwrap();
        let known = temp.path().join("known_hosts");
        let mut chain = Vec::new();
        for (port, password) in ports.into_iter().zip(["first", "second", "target"]) {
            let mut ssh = hop(&known, port, chain.last(), Default::default())
                .await
                .unwrap();
            ssh_auth::password(&mut ssh, "fixture", password.to_owned().into())
                .await
                .unwrap();
            chain.push(ssh);
        }
        for port in ports {
            assert_eq!(
                russh::keys::known_hosts::known_host_keys_path("127.0.0.1", port, &known)
                    .unwrap()
                    .len(),
                1
            );
        }
        for (index, port) in ports.into_iter().enumerate() {
            let wrong = temp.path().join(format!("wrong-{index}"));
            let key = PrivateKey::random(&mut safe_rng(), Algorithm::Ed25519).unwrap();
            russh::keys::known_hosts::learn_known_hosts_path(
                "127.0.0.1",
                port,
                key.public_key(),
                &wrong,
            )
            .unwrap();
            let via = index.checked_sub(1).map(|prev| &chain[prev]);
            let failure = hop(&wrong, port, via, Default::default())
                .await
                .err()
                .unwrap();
            assert!(failure.starts_with(&format!("HOST_KEY_CHANGED: 127.0.0.1:{port}")));
        }
    })
    .await
    .expect("two-jump chain timed out");
}
