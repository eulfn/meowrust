//! A page's WebSocket connection: the opening handshake and the framing are `tungstenite`'s;
//! the TCP connection, the proxy tunnel and the TLS are this crate's, so a `wss:` socket is verified
//! by the same rustls configuration and certificate exceptions as the page's own requests.
//!
//! What the connection refuses before any byte leaves: a scheme other than `ws`/`wss`, a `ws:` socket
//! from an `https` page (mixed content), and a socket from a public page to this machine or the
//! local network (each resolved address is checked, so a name that resolves to one is refused too).
//! A `ws:` socket to a host on the HSTS list goes out as `wss:`. No cookies are sent.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

use blitz_traits::net::Url;
use rustls::pki_types::ServerName;
use rustls::{ClientConnection, StreamOwned};
use tungstenite::client::IntoClientRequest;
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::protocol::{CloseFrame, WebSocketConfig};
use tungstenite::{Message, WebSocket};

/// Largest message, and largest frame, a socket accepts from the server: a bigger one closes the
/// socket with 1009 rather than growing the page's memory.
pub const WS_MAX_MESSAGE: usize = 1 << 20;

/// How long the TCP connection, the proxy tunnel and the opening handshake may take together.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// The bytes under the socket: plain TCP, or TLS over it.
pub enum WsStream {
    Plain(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl WsStream {
    fn tcp(&self) -> &TcpStream {
        match self {
            WsStream::Plain(s) => s,
            WsStream::Tls(s) => &s.sock,
        }
    }
}

impl Read for WsStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            WsStream::Plain(s) => s.read(buf),
            WsStream::Tls(s) => s.read(buf),
        }
    }
}

impl Write for WsStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            WsStream::Plain(s) => s.write(buf),
            WsStream::Tls(s) => s.write(buf),
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            WsStream::Plain(s) => s.flush(),
            WsStream::Tls(s) => s.flush(),
        }
    }
}

/// What a socket read gives the page.
#[derive(Debug, PartialEq, Eq)]
pub enum WsIncoming {
    Text(String),
    Binary(Vec<u8>),
    /// The connection ended: the close code and reason the server sent (1005 and "" when it sent none),
    /// and whether the closing handshake completed. An abrupt end is 1006, not clean.
    Closed {
        code: u16,
        reason: String,
        clean: bool,
    },
}

/// An open socket.
pub struct WsSocket {
    inner: WebSocket<WsStream>,
    /// The subprotocol the server chose, or "".
    pub protocol: String,
}

/// Whether `ip` is this machine or the local network: loopback, private, link-local, carrier-grade
/// NAT, unspecified, or an IPv4-mapped IPv6 address of one of those.
fn local_address(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || (o[0] == 100 && (64..128).contains(&o[1]))
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return local_address(IpAddr::V4(v4));
            }
            let first = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
        }
    }
}

/// Whether a host name, as written in a URL, is this machine or the local network on its face.
fn local_host(host: &str) -> bool {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare.parse::<IpAddr>() {
        return local_address(ip);
    }
    let lower = bare.to_ascii_lowercase();
    lower == "localhost" || lower.ends_with(".localhost")
}

/// Whether the document at `doc_url` is a public page: an http(s) page whose host is not this machine
/// or the local network. A `file:` page, or one with no host, is the user's own and is not public.
fn public_document(doc_url: &str) -> bool {
    let Ok(url) = Url::parse(doc_url) else {
        return false;
    };
    matches!(url.scheme(), "http" | "https") && url.host_str().is_some_and(|h| !local_host(h))
}

/// The URL a socket to `url` (already absolute) opens for the document at `doc_url`, after the HSTS
/// upgrade, or why it is refused.
pub fn ws_target(doc_url: &str, url: &str) -> Result<Url, String> {
    let mut target = Url::parse(url).map_err(|_| "invalid WebSocket url".to_owned())?;
    match target.scheme() {
        "ws" | "wss" => {}
        other => return Err(format!("a WebSocket cannot use the {other} scheme")),
    }
    let host = target
        .host_str()
        .ok_or("a WebSocket url needs a host")?
        .to_owned();
    if target.scheme() == "ws" && crate::hsts_known(&host) {
        target
            .set_scheme("wss")
            .map_err(|()| "invalid WebSocket url".to_owned())?;
    }
    let doc_https = Url::parse(doc_url).is_ok_and(|d| d.scheme() == "https");
    if doc_https && target.scheme() == "ws" {
        return Err("mixed content: an https page cannot open a ws: socket".to_owned());
    }
    Ok(target)
}

/// Open a socket to `url` (already absolute) for the document at `doc_url`, offering `protocols`.
pub fn ws_connect(doc_url: &str, url: &str, protocols: &[String]) -> Result<WsSocket, String> {
    let target = ws_target(doc_url, url)?;
    let host = target.host_str().unwrap_or_default().to_owned();
    let tls = target.scheme() == "wss";
    let port = target.port().unwrap_or(if tls { 443 } else { 80 });
    let public = public_document(doc_url);
    if public && local_host(&host) {
        return Err(
            "a public page cannot open a socket to this machine or the local network".to_owned(),
        );
    }

    let tcp = connect_tcp(&host, port, public)?;
    tcp.set_read_timeout(Some(CONNECT_TIMEOUT)).ok();
    tcp.set_write_timeout(Some(CONNECT_TIMEOUT)).ok();
    tcp.set_nodelay(true).ok();
    let stream = if tls {
        let config = super::client_config(&host, port, &ureq::tls::TlsConfig::default())
            .map_err(|e| format!("tls: {e}"))?;
        let bare = host
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_owned();
        let name = ServerName::try_from(bare).map_err(|_| "tls: invalid server name".to_owned())?;
        let conn =
            ClientConnection::new(Arc::clone(&config), name).map_err(|e| format!("tls: {e}"))?;
        WsStream::Tls(Box::new(StreamOwned::new(conn, tcp)))
    } else {
        WsStream::Plain(tcp)
    };

    let mut request = target
        .as_str()
        .into_client_request()
        .map_err(|e| format!("invalid WebSocket request: {e}"))?;
    let headers = request.headers_mut();
    if let Some(origin) = crate::site::origin(doc_url)
        && let Ok(value) = origin.parse()
    {
        headers.insert("origin", value);
    }
    if let Ok(value) = crate::USER_AGENT.parse() {
        headers.insert("user-agent", value);
    }
    if !protocols.is_empty()
        && let Ok(value) = protocols.join(", ").parse()
    {
        headers.insert("sec-websocket-protocol", value);
    }
    let config = WebSocketConfig::default()
        .max_message_size(Some(WS_MAX_MESSAGE))
        .max_frame_size(Some(WS_MAX_MESSAGE));
    let (inner, response) = tungstenite::client::client_with_config(request, stream, Some(config))
        .map_err(|e| format!("WebSocket handshake failed: {e}"))?;
    let protocol = response
        .headers()
        .get("sec-websocket-protocol")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .trim()
        .to_owned();
    if !protocol.is_empty() && !protocols.contains(&protocol) {
        return Err("the server chose a subprotocol the page did not offer".to_owned());
    }
    Ok(WsSocket { inner, protocol })
}

/// The TCP connection: through the environment's HTTP proxy when it names one for this host (the
/// tunnel ureq's own requests use), else straight to each resolved address in turn. A public page's
/// socket refuses any address on this machine or the local network.
fn connect_tcp(host: &str, port: u16, public: bool) -> Result<TcpStream, String> {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let proxy = ureq::Proxy::try_from_env().filter(|p| {
        let probe = format!("https://{host}:{port}/");
        let uri = probe.parse::<ureq::http::Uri>();
        matches!(p.protocol(), ureq::ProxyProtocol::Http) && uri.is_ok_and(|u| !p.is_no_proxy(&u))
    });
    if let Some(proxy) = proxy {
        let addr = (proxy.host(), proxy.port())
            .to_socket_addrs()
            .map_err(|e| format!("proxy: {e}"))?
            .next()
            .ok_or("proxy: no address")?;
        let mut tcp = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
            .map_err(|e| format!("proxy: {e}"))?;
        tcp.set_read_timeout(Some(CONNECT_TIMEOUT)).ok();
        let authority = if bare.contains(':') {
            format!("[{bare}]:{port}")
        } else {
            format!("{bare}:{port}")
        };
        write!(
            tcp,
            "CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n\r\n"
        )
        .map_err(|e| format!("proxy: {e}"))?;
        // The proxy's answer is read a byte at a time up to the blank line, so no byte of the tunnel
        // that follows is taken out of the stream.
        let mut reader = BufReader::with_capacity(1, &tcp);
        let mut status = String::new();
        reader
            .read_line(&mut status)
            .map_err(|e| format!("proxy: {e}"))?;
        if !status
            .split_whitespace()
            .nth(1)
            .is_some_and(|code| code.starts_with('2'))
        {
            return Err(format!("proxy refused the tunnel: {}", status.trim()));
        }
        loop {
            let mut line = String::new();
            let n = reader
                .read_line(&mut line)
                .map_err(|e| format!("proxy: {e}"))?;
            if n == 0 || line == "\r\n" || line == "\n" {
                break;
            }
        }
        drop(reader);
        return Ok(tcp);
    }
    let addrs: Vec<SocketAddr> = (bare, port)
        .to_socket_addrs()
        .map_err(|e| format!("could not resolve {host}: {e}"))?
        .collect();
    if public && addrs.iter().any(|a| local_address(a.ip())) {
        return Err(
            "a public page cannot open a socket to this machine or the local network".to_owned(),
        );
    }
    let mut last = format!("could not resolve {host}");
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(tcp) => return Ok(tcp),
            Err(e) => last = format!("could not connect to {host}: {e}"),
        }
    }
    Err(last)
}

impl WsSocket {
    /// How long [`WsSocket::read`] waits for the server before it answers `Ok(None)`.
    pub fn set_poll_timeout(&mut self, timeout: Duration) {
        self.inner
            .get_ref()
            .tcp()
            .set_read_timeout(Some(timeout))
            .ok();
    }

    /// The next message or the end of the connection, or `None` when nothing arrived within the
    /// poll timeout. Pings are answered by the library as the read runs.
    pub fn read(&mut self) -> Option<WsIncoming> {
        match self.inner.read() {
            Ok(Message::Text(t)) => Some(WsIncoming::Text(t.as_str().to_owned())),
            Ok(Message::Binary(b)) => Some(WsIncoming::Binary(b.to_vec())),
            Ok(Message::Close(frame)) => {
                // Read on until the library reports the closing handshake done, so the reply to the
                // server's close goes out; the frame is what the page sees.
                let (code, reason) = frame.map_or((1005, String::new()), |f| {
                    (u16::from(f.code), f.reason.as_str().to_owned())
                });
                let _ = self.inner.flush();
                Some(WsIncoming::Closed {
                    code,
                    reason,
                    clean: true,
                })
            }
            Ok(_) => None,
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                None
            }
            Err(tungstenite::Error::Capacity(_)) => Some(WsIncoming::Closed {
                code: 1009,
                reason: String::new(),
                clean: false,
            }),
            Err(_) => Some(WsIncoming::Closed {
                code: 1006,
                reason: String::new(),
                clean: false,
            }),
        }
    }

    /// Queue and send one text message.
    pub fn send_text(&mut self, text: String) -> Result<(), String> {
        self.inner
            .send(Message::Text(text.into()))
            .map_err(|e| e.to_string())
    }

    /// Queue and send one binary message.
    pub fn send_binary(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        self.inner
            .send(Message::Binary(bytes.into()))
            .map_err(|e| e.to_string())
    }

    /// Start the closing handshake with `code` and `reason`.
    pub fn close(&mut self, code: u16, reason: &str) {
        let frame = CloseFrame {
            code: CloseCode::from(code),
            reason: reason.to_owned().into(),
        };
        let _ = self.inner.close(Some(frame));
        let _ = self.inner.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_addresses_are_this_machine_and_the_local_network() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.1.1",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(local_address(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["93.184.216.34", "8.8.8.8", "2606:4700::1111", "100.128.0.1"] {
            assert!(!local_address(ip.parse().unwrap()), "{ip}");
        }
        assert!(local_host("localhost") && local_host("app.localhost") && local_host("[::1]"));
        assert!(!local_host("example.com"));
    }

    #[test]
    fn a_target_is_ws_or_wss_and_never_ws_from_https() {
        assert!(ws_target("http://a.test/", "ws://a.test/").is_ok());
        assert!(ws_target("https://a.test/", "wss://a.test/").is_ok());
        assert!(ws_target("https://a.test/", "ws://a.test/").is_err());
        assert!(ws_target("http://a.test/", "http://a.test/").is_err());
        assert!(public_document("https://example.com/") && !public_document("http://127.0.0.1/"));
        assert!(!public_document("file:///tmp/x.html"));
    }
}
