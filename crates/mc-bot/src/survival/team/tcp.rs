//! A local-socket transport (127.0.0.1 only) for bots that run as separate processes: a server
//! loop for the coordinator process and a client `connect`. The Minecraft ports 25565 and 25575
//! are refused. Reads are non-blocking and keep partial lines, so a slow peer never loses data.

use super::coord::Coordinator;
use super::transport::{serve, Transport};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Ports that belong to the game server and its RCON.
pub const FORBIDDEN_PORTS: [u16; 2] = [25565, 25575];

/// Port 0 asks the OS for a free port (tests).
pub fn check_port(port: u16) -> io::Result<u16> {
    if FORBIDDEN_PORTS.contains(&port) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("port {port} is the game server's; pick another")));
    }
    Ok(port)
}

pub fn parse_port(s: &str) -> io::Result<u16> {
    let p = s.trim().parse::<u16>().map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, format!("not a port: {s}")))?;
    check_port(p)
}

pub struct TcpTransport {
    stream: TcpStream,
    buf: Vec<u8>,
    closed: bool,
}

impl TcpTransport {
    fn new(stream: TcpStream) -> io::Result<Self> {
        stream.set_nonblocking(true)?;
        stream.set_nodelay(true).ok();
        Ok(TcpTransport { stream, buf: Vec::new(), closed: false })
    }

    /// The peer hung up and every complete line it sent has been read.
    pub fn is_closed(&self) -> bool {
        self.closed && !self.buf.contains(&b'\n')
    }

    fn fill(&mut self) -> io::Result<()> {
        let mut chunk = [0u8; 1024];
        while !self.closed {
            match self.stream.read(&mut chunk) {
                Ok(0) => self.closed = true,
                Ok(n) => self.buf.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
}

impl Transport for TcpTransport {
    fn send_line(&mut self, line: &str) -> io::Result<()> {
        let data = format!("{line}\n");
        let mut sent = 0;
        let start = Instant::now();
        while sent < data.len() {
            match self.stream.write(&data.as_bytes()[sent..]) {
                Ok(n) => sent += n,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock && start.elapsed() < Duration::from_secs(2) => std::thread::sleep(Duration::from_millis(1)),
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn recv_line(&mut self) -> io::Result<Option<String>> {
        self.fill()?;
        let Some(i) = self.buf.iter().position(|b| *b == b'\n') else { return Ok(None) };
        let line: Vec<u8> = self.buf.drain(..=i).collect();
        Ok(Some(String::from_utf8_lossy(&line[..i]).trim_end_matches('\r').to_string()))
    }
}

/// Listen on 127.0.0.1 only.
pub fn bind_local(port: u16) -> io::Result<TcpListener> {
    let l = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, check_port(port)?)))?;
    l.set_nonblocking(true)?;
    Ok(l)
}

pub fn connect_local(port: u16) -> io::Result<TcpTransport> {
    let port = check_port(port)?;
    TcpTransport::new(TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), Duration::from_secs(2))?)
}

/// Send one line and wait up to `timeout` for the reply line.
pub fn request(t: &mut dyn Transport, line: &str, timeout: Duration) -> io::Result<Option<String>> {
    t.send_line(line)?;
    let start = Instant::now();
    loop {
        if let Some(l) = t.recv_line()? {
            return Ok(Some(l));
        }
        if start.elapsed() >= timeout {
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

pub struct Server {
    listener: TcpListener,
    conns: Vec<TcpTransport>,
}

impl Server {
    pub fn new(listener: TcpListener) -> Self {
        Server { listener, conns: Vec::new() }
    }

    pub fn port(&self) -> io::Result<u16> {
        Ok(self.listener.local_addr()?.port())
    }

    pub fn connections(&self) -> usize {
        self.conns.len()
    }

    /// Accept new connections and answer everything waiting; returns the messages handled.
    pub fn poll(&mut self, coord: &mut Coordinator, now: u64) -> io::Result<usize> {
        loop {
            match self.listener.accept() {
                Ok((s, _)) => self.conns.push(TcpTransport::new(s)?),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
        }
        let mut n = 0;
        for c in &mut self.conns {
            n += serve(coord, c, now).unwrap_or(0);
        }
        self.conns.retain(|c| !c.is_closed());
        Ok(n)
    }
}

/// The coordinator process's main loop: poll the sockets, run `coord.tick` once per `tick_ms`,
/// until `stop` is set. Ticks are counted from the start of the loop.
pub fn serve_loop(coord: &mut Coordinator, server: &mut Server, stop: &AtomicBool, tick_ms: u64) -> io::Result<()> {
    let start = Instant::now();
    let tick_ms = tick_ms.max(1);
    let mut last = 0;
    while !stop.load(Ordering::Relaxed) {
        let now = start.elapsed().as_millis() as u64 / tick_ms;
        server.poll(coord, now)?;
        if now != last {
            coord.tick(now);
            last = now;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    Ok(())
}
