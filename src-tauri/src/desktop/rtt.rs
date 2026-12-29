//! Read the RTT of the desktop transport itself. A separate probe would measure a
//! different connection and could bypass a user-selected SSH route.
use std::net::TcpStream;

pub(super) fn observe(socket: &tokio::net::TcpStream) -> Option<TcpStream> {
    #[cfg(unix)]
    let handle = std::os::fd::AsFd::as_fd(socket);
    #[cfg(windows)]
    let handle = std::os::windows::io::AsSocket::as_socket(socket);
    handle.try_clone_to_owned().ok().map(TcpStream::from)
}

#[cfg(any(target_os = "linux", target_vendor = "apple"))]
pub(super) fn milliseconds(socket: &TcpStream) -> Option<u32> {
    #[cfg(target_vendor = "apple")]
    use libc::{tcp_connection_info as Info, TCP_CONNECTION_INFO as OPTION};
    #[cfg(target_os = "linux")]
    use libc::{tcp_info as Info, TCP_INFO as OPTION};
    use std::{mem, os::fd::AsRawFd};

    let mut info = mem::MaybeUninit::<Info>::zeroed();
    let mut size = mem::size_of::<Info>() as libc::socklen_t;
    // SAFETY: The socket lives for the call and size matches the output buffer.
    // Zero initialization covers fields absent from older kernels.
    let result = unsafe {
        libc::getsockopt(
            socket.as_raw_fd(),
            libc::IPPROTO_TCP,
            OPTION,
            info.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if result != 0 {
        return None;
    }
    // SAFETY: Both platform structs contain plain integer fields only.
    let info = unsafe { info.assume_init() };
    #[cfg(target_vendor = "apple")]
    let ms = info.tcpi_srtt;
    #[cfg(target_os = "linux")]
    let ms = info.tcpi_rtt.div_ceil(1000);
    (ms > 0).then_some(ms)
}

#[cfg(windows)]
pub(super) fn milliseconds(socket: &TcpStream) -> Option<u32> {
    use std::{mem::size_of_val, os::windows::io::AsRawSocket, ptr};
    use windows_sys::Win32::Networking::WinSock::{TCP_INFO_v0, WSAIoctl, SIO_TCP_INFO};

    let version = 0u32;
    let mut info = TCP_INFO_v0::default();
    let mut size = 0;
    // SAFETY: This synchronous query borrows a live socket and versioned buffers
    // whose lengths are passed in bytes. No completion routine retains them.
    let result = unsafe {
        WSAIoctl(
            socket.as_raw_socket() as _,
            SIO_TCP_INFO,
            ptr::from_ref(&version).cast(),
            size_of_val(&version) as u32,
            ptr::from_mut(&mut info).cast(),
            size_of_val(&info) as u32,
            &mut size,
            ptr::null_mut(),
            None,
        )
    };
    (result == 0 && size as usize == size_of_val(&info) && info.RttUs > 0)
        .then(|| info.RttUs.div_ceil(1000))
}

#[cfg(not(any(target_vendor = "apple", target_os = "linux", windows)))]
pub(super) fn milliseconds(_: &TcpStream) -> Option<u32> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn sampling_does_not_consume_transport_data() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut client = tokio::net::TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut peer, _) = listener.accept().await.unwrap();
        let observer = observe(&client).unwrap();
        peer.write_all(b"rdp").await.unwrap();
        let _ = milliseconds(&observer);
        drop(observer);
        let mut received = [0; 3];
        client.read_exact(&mut received).await.unwrap();
        assert_eq!(&received, b"rdp");
    }
}
