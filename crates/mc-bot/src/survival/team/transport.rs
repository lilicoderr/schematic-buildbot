//! Line transports: a `Transport` is one end of a connection that carries one message per line.
//! `ChannelTransport` is the in-process version (threads); `LineTransport` wraps any reader and
//! writer pair, so a local socket, a pipe or test buffers work the same way.

use super::coord::Coordinator;
use super::msg::{Msg, Reply};
use std::io::{self, BufRead, Write};
use std::sync::mpsc::{channel, Receiver, Sender};

pub trait Transport {
    fn send_line(&mut self, line: &str) -> io::Result<()>;
    /// The next line, or `None` when nothing is waiting (or the peer closed).
    fn recv_line(&mut self) -> io::Result<Option<String>>;
}

pub struct ChannelTransport {
    tx: Sender<String>,
    rx: Receiver<String>,
}

/// Two ends of one in-process connection.
pub fn channel_pair() -> (ChannelTransport, ChannelTransport) {
    let (a_tx, b_rx) = channel();
    let (b_tx, a_rx) = channel();
    (ChannelTransport { tx: a_tx, rx: a_rx }, ChannelTransport { tx: b_tx, rx: b_rx })
}

impl Transport for ChannelTransport {
    fn send_line(&mut self, line: &str) -> io::Result<()> {
        self.tx.send(line.to_string()).map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "peer gone"))
    }

    fn recv_line(&mut self) -> io::Result<Option<String>> {
        Ok(self.rx.try_recv().ok())
    }
}

/// The reader should not block (a socket with a read timeout or in non-blocking mode).
pub struct LineTransport<R: BufRead, W: Write> {
    pub reader: R,
    pub writer: W,
}

impl<R: BufRead, W: Write> Transport for LineTransport<R, W> {
    fn send_line(&mut self, line: &str) -> io::Result<()> {
        self.writer.write_all(line.as_bytes())?;
        self.writer.write_all(b"\n")?;
        self.writer.flush()
    }

    fn recv_line(&mut self) -> io::Result<Option<String>> {
        let mut s = String::new();
        match self.reader.read_line(&mut s) {
            Ok(0) => Ok(None),
            Ok(_) => Ok(Some(s.trim_end().to_string())),
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// Answer every message waiting on `t` (one reply line per message; a line that does not parse
/// gets `DENIED bad message`). Returns how many messages were handled.
pub fn serve(coord: &mut Coordinator, t: &mut dyn Transport, now: u64) -> io::Result<usize> {
    let mut n = 0;
    while let Some(line) = t.recv_line()? {
        let reply = match Msg::decode(&line) {
            Some(m) => coord.handle(m, now),
            None => Reply::Denied("bad message".to_string()),
        };
        t.send_line(&reply.encode())?;
        n += 1;
    }
    Ok(n)
}

/// Bot side: send one message and read the reply (None when the coordinator has not answered).
pub fn ask(t: &mut dyn Transport, m: &Msg) -> io::Result<Option<Reply>> {
    t.send_line(&m.encode())?;
    Ok(t.recv_line()?.and_then(|l| Reply::decode(&l)))
}
