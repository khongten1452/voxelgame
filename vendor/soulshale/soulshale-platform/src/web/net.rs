use std::future::{Future, Ready, ready};
use std::io;
use std::net::SocketAddr;

pub use std::net::{TcpListener, TcpStream, UdpSocket};

/// Stub of `tokio::net::tcp` (tokio without the `net` feature has none).
pub mod tcp {
    pub use std::net::TcpListener;
    pub use std::net::TcpStream;
}

use super::Web;
use crate::net::{Network, blocking};

impl Network for Web {
    const UDP: bool = false;

    fn listen(_addr: SocketAddr) -> impl Future<Output = io::Result<TcpListener>> + Send {
        ready(Err(io::ErrorKind::Unsupported.into()))
    }

    fn connect(_addr: SocketAddr) -> impl Future<Output = io::Result<TcpStream>> + Send {
        ready(Err(io::ErrorKind::Unsupported.into()))
    }

    fn bind_udp(_addr: SocketAddr) -> impl Future<Output = io::Result<UdpSocket>> + Send {
        ready(Err(io::ErrorKind::Unsupported.into()))
    }

    fn lookup(_host: &str) -> impl Future<Output = io::Result<Vec<SocketAddr>>> + Send {
        ready(Err(io::ErrorKind::Unsupported.into()))
    }

    fn bind_udp_blocking(_addr: SocketAddr) -> io::Result<blocking::UdpSocket> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn limit_unsent(_stream: &TcpStream, _bytes: u32) -> io::Result<()> {
        Ok(())
    }

    fn duplicate_listener(_listener: &TcpListener) -> io::Result<blocking::TcpListener> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn duplicate_udp(socket: &UdpSocket) -> io::Result<blocking::UdpSocket> {
        Err(io::ErrorKind::Unsupported.into())
    }
}
