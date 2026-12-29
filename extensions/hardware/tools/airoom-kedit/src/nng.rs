

use std::{hash::{BuildHasher, Hasher}, time::Duration};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream as Stream;

pub const REQ0: u16 = 0x30;
pub const REP0: u16 = 0x31;

pub const MAX_MESSAGE: u64 = 1 << 26;

pub const NEGOTIATE: Duration = Duration::from_secs(10);
const MESSAGE: u8 = 1;
const ID_BIT: u32 = 0x8000_0000;

pub fn hello(proto: u16) -> [u8; 8] { let p = proto.to_be_bytes(); [0, b'S', b'P', 0, p[0], p[1], 0, 0] }

pub fn peer_of(h: &[u8; 8]) -> Result<u16, String> {
    if h[0] != 0 || h[1] != b'S' || h[2] != b'P' || h[3] != 0 || h[6] != 0 || h[7] != 0 { return Err("Protocol error".into()) } // NNG_EPROTO's words
    Ok(u16::from_be_bytes([h[4], h[5]]))
}

pub fn head(len: u64) -> [u8; 9] { let l = len.to_be_bytes(); [MESSAGE, l[0], l[1], l[2], l[3], l[4], l[5], l[6], l[7]] }

pub fn length_of(h: &[u8; 9]) -> Result<u64, String> {
    if h[0] != MESSAGE { return Err("Protocol error".into()) }
    let len = u64::from_be_bytes([h[1], h[2], h[3], h[4], h[5], h[6], h[7], h[8]]);
    if len > MAX_MESSAGE { return Err(format!("KiCad's reply is {len} bytes, over the {MAX_MESSAGE} this hub takes")) }
    Ok(len)
}

pub fn frame(id: u32, body: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(13 + body.len());
    v.extend_from_slice(&head(4 + body.len() as u64)); v.extend_from_slice(&id.to_be_bytes()); v.extend_from_slice(body); v
}

pub fn split(payload: &[u8]) -> Option<(u32, &[u8])> {
    let id = u32::from_be_bytes(payload.get(..4)?.try_into().ok()?);
    (id & ID_BIT != 0).then(|| (id, &payload[4..]))
}

pub fn next_id(id: u32) -> u32 { ID_BIT | (id.wrapping_add(1) & !ID_BIT) }
fn first_id() -> u32 { ID_BIT | (std::collections::hash_map::RandomState::new().build_hasher().finish() as u32) }

async fn read_message<S: AsyncRead + Unpin>(s: &mut S) -> Result<Vec<u8>, String> {
    let mut h = [0u8; 9];
    s.read_exact(&mut h).await.map_err(gone)?;
    let len = length_of(&h)?;
    let mut v = Vec::with_capacity(len.min(1 << 20) as usize); // grown as it arrives: the length is the peer's word
    let got = (&mut *s).take(len).read_to_end(&mut v).await.map_err(gone)?;
    if (got as u64) < len { return Err(CLOSED.into()) }
    Ok(v)
}
pub const CLOSED: &str = "KiCad closed the connection before answering; request outcome unknown";
fn gone(e: std::io::Error) -> String { if matches!(e.kind(), std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::BrokenPipe) { CLOSED.into() } else { format!("KiCad IPC connection failed: {e}; request outcome unknown") } }

fn dial_words(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() { NotFound | ConnectionRefused => "Connection refused".into(), PermissionDenied => "Permission denied".into(), _ => e.to_string() }
}

pub struct Req { s: Stream, id: u32 }
impl Req {

    pub async fn dial(path: &str) -> Result<Req, String> {
        let say = |w: String| format!("dial ipc://{path}: {w}");
        let s = Stream::connect(path).await.map_err(|e| say(dial_words(&e)))?;
        match tokio::time::timeout(NEGOTIATE, Self::hellos(s)).await {
            Ok(r) => r.map_err(say),
            Err(_) => Err(say("Timed out".into())),
        }
    }
    async fn hellos(mut s: Stream) -> Result<Req, String> {
        s.write_all(&hello(REQ0)).await.map_err(|e| e.to_string())?;
        let mut h = [0u8; 8];
        s.read_exact(&mut h).await.map_err(|e| e.to_string())?;
        if peer_of(&h)? != REP0 { return Err("Protocol error".into()) } // req0_pipe_start: only a REP0 is a peer
        Ok(Req { s, id: first_id() })
    }

    pub async fn request(&mut self, body: &[u8]) -> Result<Vec<u8>, String> {
        self.id = next_id(self.id);
        self.s.write_all(&frame(self.id, body)).await.map_err(gone)?;
        loop {
            let m = read_message(&mut self.s).await?;
            if let Some((id, reply)) = split(&m) { if id == self.id { return Ok(reply.to_vec()) } }
        }
    }
}
