//! Per-listener HTTP feeds from the existing encoded desktop master.
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{SyncSender, sync_channel},
    },
    time::Duration,
};

const MAX_OUTPUTS: usize = 4;
const MAX_OPEN_SOCKETS: usize = 8;
const SOCKET_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_HEADER: u64 = 4096;
type Chunk = Arc<[u8]>;

struct Listener {
    socket: TcpStream,
    audio: SyncSender<Chunk>,
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}

#[derive(Default)]
struct State {
    outputs: Mutex<HashMap<String, Option<Listener>>>,
    stopped: AtomicBool,
    inflight: AtomicUsize,
}

pub(super) struct Output {
    address: SocketAddr,
    state: Arc<State>,
}

impl Output {
    pub fn start(ip: IpAddr) -> std::io::Result<Self> {
        let listener = TcpListener::bind(SocketAddr::new(ip, 0))?;
        let address = listener.local_addr()?;
        let state = Arc::new(State::default());
        let worker_state = state.clone();
        std::thread::Builder::new()
            .name("join-listener".into())
            .spawn(move || accept(listener, worker_state))?;
        Ok(Self { address, state })
    }

    pub fn open(&self) -> Result<(u16, String), String> {
        let mut outputs = self.state.outputs.lock().unwrap();
        if self.state.stopped.load(Ordering::Acquire) || outputs.len() >= MAX_OUTPUTS {
            return Err("Too many devices are listening to this computer.".into());
        }
        let token = amp_core::coordination::token();
        outputs.insert(token.clone(), None);
        Ok((self.address.port(), token))
    }

    pub fn active(&self) -> bool {
        !self.state.outputs.lock().unwrap().is_empty()
    }

    pub fn close(&self, token: &str) {
        self.state.outputs.lock().unwrap().remove(token);
    }

    pub fn publish(&self, bytes: &[u8]) {
        let mut outputs = self.state.outputs.lock().unwrap();
        if !outputs.values().any(Option::is_some) {
            return;
        }
        let chunk = Chunk::from(bytes);
        for listener in outputs.values_mut() {
            if listener
                .as_ref()
                .is_some_and(|client| client.audio.try_send(chunk.clone()).is_err())
            {
                *listener = None;
            }
        }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        self.state.stopped.store(true, Ordering::Release);
        self.state.outputs.lock().unwrap().clear();
        let _ = TcpStream::connect_timeout(&self.address, SOCKET_TIMEOUT);
    }
}

fn accept(listener: TcpListener, state: Arc<State>) {
    for incoming in listener.incoming() {
        if state.stopped.load(Ordering::Acquire) {
            break;
        }
        let Ok(socket) = incoming else { break };
        if state.inflight.fetch_add(1, Ordering::AcqRel) >= MAX_OPEN_SOCKETS {
            state.inflight.fetch_sub(1, Ordering::AcqRel);
            continue;
        }
        let worker = state.clone();
        if std::thread::Builder::new()
            .name("join-speaker".into())
            .spawn(move || {
                let _ = serve(socket, &worker);
                worker.inflight.fetch_sub(1, Ordering::AcqRel);
            })
            .is_err()
        {
            state.inflight.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

fn offer_token(reader: &mut impl BufRead) -> Option<String> {
    let mut header = String::new();
    reader.read_line(&mut header).ok()?;
    let (method_path, version) = header
        .trim_end_matches(['\r', '\n'])
        .strip_prefix("GET ")?
        .split_once(' ')?;
    if !matches!(version, "HTTP/1.0" | "HTTP/1.1") {
        return None;
    }
    let path = method_path.strip_prefix("/live/")?.strip_suffix(".mp3")?;
    if path.len() != 36
        || !path
            .bytes()
            .all(|byte| byte == b'-' || byte.is_ascii_hexdigit())
    {
        return None;
    }
    let token = path.to_owned();
    loop {
        header.clear();
        if reader.read_line(&mut header).ok()? == 0 {
            return None;
        }
        if header == "\r\n" || header == "\n" {
            return Some(token);
        }
    }
}

fn serve(mut socket: TcpStream, state: &State) -> std::io::Result<()> {
    socket.set_read_timeout(Some(SOCKET_TIMEOUT))?;
    socket.set_write_timeout(Some(SOCKET_TIMEOUT))?;
    let Some(token) = offer_token(&mut BufReader::new((&socket).take(MAX_HEADER))) else {
        return Ok(());
    };
    let (tx, rx) = sync_channel(8);
    let admitted = {
        let mut outputs = state.outputs.lock().unwrap();
        if let Some(output) = outputs.get_mut(&token)
            && !state.stopped.load(Ordering::Acquire)
        {
            *output = Some(Listener {
                socket: socket.try_clone()?,
                audio: tx,
            });
            true
        } else {
            false
        }
    };
    if !admitted {
        return socket.write_all(b"HTTP/1.0 404 Not Found\r\nConnection: close\r\n\r\n");
    }
    socket.write_all(b"HTTP/1.0 200 OK\r\nContent-Type: audio/mpeg\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n")?;
    while let Ok(chunk) = rx.recv() {
        socket.write_all(&chunk)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listen(address: SocketAddr, token: &str) -> BufReader<TcpStream> {
        let mut incoming = TcpStream::connect(address).unwrap();
        incoming.set_read_timeout(Some(SOCKET_TIMEOUT)).unwrap();
        write!(
            incoming,
            "GET /live/{token}.mp3 HTTP/1.1\r\nHost: localhost\r\n\r\n"
        )
        .unwrap();
        let mut reader = BufReader::new(incoming);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert!(line.starts_with("HTTP/1.0 200"));
        loop {
            line.clear();
            assert!(reader.read_line(&mut line).unwrap() > 0);
            if line == "\r\n" {
                break;
            }
        }
        reader
    }

    #[test]
    fn each_listener_receives_the_same_master_and_can_leave_independently() {
        let output = Output::start("127.0.0.1".parse().unwrap()).unwrap();
        let (_, first) = output.open().unwrap();
        let (_, second) = output.open().unwrap();
        let mut player1 = listen(output.address, &first);
        let mut player2 = listen(output.address, &second);
        output.publish(b"test");
        let mut memory = [0; 4];
        for player in [&mut player1, &mut player2] {
            player.read_exact(&mut memory).unwrap();
            assert_eq!(&memory, b"test");
        }
        output.close(&first);
        match player1.read(&mut memory) {
            Ok(0) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted
                ) => {}
            other => panic!("Stopped output stayed connected: {other:?}"),
        }
        output.publish(b"next");
        player2.read_exact(&mut memory).unwrap();
        assert_eq!(&memory, b"next");
    }
}
