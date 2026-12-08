#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-voip — VoIP signaling (SIP) message handling.
//!
//! Parses SIP request and status messages (RFC 3261 subset): start line,
//! Via/From/To/CSeq/Call-ID/Contact/Max-Forwards headers, Content-Length
//! body split, and compact-header forms. Std-only.

use std::collections::BTreeMap;
use std::fmt;

/// SIP methods (request methods we recognize).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SipMethod {
    Invite,
    Ack,
    Bye,
    Cancel,
    Register,
    Options,
    Prack,
    Update,
    Info,
    Subscribe,
    Notify,
    Publish,
    Message,
    Refer,
    Other,
}

impl SipMethod {
    pub fn parse(s: &str) -> Self {
        match s {
            "INVITE" => Self::Invite,
            "ACK" => Self::Ack,
            "BYE" => Self::Bye,
            "CANCEL" => Self::Cancel,
            "REGISTER" => Self::Register,
            "OPTIONS" => Self::Options,
            "PRACK" => Self::Prack,
            "UPDATE" => Self::Update,
            "INFO" => Self::Info,
            "SUBSCRIBE" => Self::Subscribe,
            "NOTIFY" => Self::Notify,
            "PUBLISH" => Self::Publish,
            "MESSAGE" => Self::Message,
            "REFER" => Self::Refer,
            _ => Self::Other,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Invite => "INVITE",
            Self::Ack => "ACK",
            Self::Bye => "BYE",
            Self::Cancel => "CANCEL",
            Self::Register => "REGISTER",
            Self::Options => "OPTIONS",
            Self::Prack => "PRACK",
            Self::Update => "UPDATE",
            Self::Info => "INFO",
            Self::Subscribe => "SUBSCRIBE",
            Self::Notify => "NOTIFY",
            Self::Publish => "PUBLISH",
            Self::Message => "MESSAGE",
            Self::Refer => "REFER",
            Self::Other => "OTHER",
        }
    }
}

/// SIP response class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SipClass {
    Trying,    // 1xx
    Success,   // 2xx
    Redirect,  // 3xx
    ClientErr, // 4xx
    ServerErr, // 5xx
    GlobalErr, // 6xx
}

impl SipClass {
    pub fn from_code(code: u16) -> Option<Self> {
        match code / 100 {
            1 => Some(Self::Trying),
            2 => Some(Self::Success),
            3 => Some(Self::Redirect),
            4 => Some(Self::ClientErr),
            5 => Some(Self::ServerErr),
            6 => Some(Self::GlobalErr),
            _ => None,
        }
    }
}

/// A parsed SIP message (request or response).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SipMessage {
    Request {
        method: SipMethod,
        request_uri: String,
        version: String,
        headers: BTreeMap<String, String>,
        body: Vec<u8>,
    },
    Response {
        version: String,
        code: u16,
        reason: String,
        headers: BTreeMap<String, String>,
        body: Vec<u8>,
    },
}

impl SipMessage {
    /// Header lookup case-insensitive (compact forms resolved).
    pub fn header(&self, name: &str) -> Option<&str> {
        let (headers, _) = match self {
            Self::Request { headers, .. } | Self::Response { headers, .. } => (headers, ()),
        };
        headers.get(&name.to_ascii_lowercase()).map(String::as_str)
    }

    pub fn headers(&self) -> &BTreeMap<String, String> {
        match self {
            Self::Request { headers, .. } | Self::Response { headers, .. } => headers,
        }
    }

    pub fn body(&self) -> &[u8] {
        match self {
            Self::Request { body, .. } | Self::Response { body, .. } => body,
        }
    }

    /// Call-ID if present.
    pub fn call_id(&self) -> Option<&str> {
        self.header("call-id")
    }

    /// CSeq if present.
    pub fn cseq(&self) -> Option<&str> {
        self.header("cseq")
    }
}

/// Compact header name → long form (RFC 3261 §20).
fn expand_compact(name: &str) -> &str {
    match name {
        "i" => "call-id",
        "m" => "contact",
        "e" => "content-encoding",
        "l" => "content-length",
        "c" => "content-type",
        "f" => "from",
        "s" => "subject",
        "k" => "supported",
        "t" => "to",
        "v" => "via",
        "o" => "event",
        "u" => "allow-events",
        "x" => "session-expires",
        "r" => "refer-to",
        "j" => "reject-contact",
        "d" => "request-disposition",
        "q" => "q",
        _ => name,
    }
}

/// Parse one SIP message from a complete buffer (headers end CRLFCRLF or LFLF).
/// Returns (message, bytes_consumed).
pub fn parse(buf: &[u8]) -> Result<(SipMessage, usize), SipError> {
    // Find header terminator
    let head_end = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| i + 4)
        .or_else(|| buf.windows(2).position(|w| w == b"\n\n").map(|i| i + 2))
        .ok_or(SipError::Incomplete)?;

    let head = std::str::from_utf8(&buf[..head_end]).map_err(|_| SipError::BadUtf8)?;
    let sep = if head.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines = head.split(sep);

    let start = lines.next().ok_or(SipError::Incomplete)?;
    let mut parts = start.split_whitespace();
    let first = parts
        .next()
        .ok_or_else(|| SipError::BadStartLine(start.into()))?;

    // Distinguish request vs response: response starts with "SIP/2.0"
    let msg = if first.starts_with("SIP/") {
        let code: u16 = parts
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| SipError::BadStartLine(start.into()))?;
        let reason = parts.collect::<Vec<_>>().join(" ");
        let headers = parse_headers(lines.collect(), sep)?;
        let body = take_body(&headers, buf, head_end)?;
        SipMessage::Response {
            version: first.to_string(),
            code,
            reason,
            headers,
            body,
        }
    } else {
        let method = SipMethod::parse(first);
        let request_uri = parts
            .next()
            .ok_or_else(|| SipError::BadStartLine(start.into()))?
            .to_string();
        let version = parts.next().unwrap_or("SIP/2.0").to_string();
        let headers = parse_headers(lines.collect(), sep)?;
        let body = take_body(&headers, buf, head_end)?;
        SipMessage::Request {
            method,
            request_uri,
            version,
            headers,
            body,
        }
    };
    let consumed = head_end + msg.body().len();
    Ok((msg, consumed))
}

fn parse_headers(lines: Vec<&str>, sep: &str) -> Result<BTreeMap<String, String>, SipError> {
    let mut h = BTreeMap::new();
    let mut last_key: Option<String> = None;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            // folded continuation — append to previous header
            if let Some(k) = &last_key {
                let entry: &mut String = h
                    .get_mut(k)
                    .ok_or(SipError::Malformed("fold without header".into()))?;
                entry.push(' ');
                entry.push_str(line.trim());
                continue;
            }
            return Err(SipError::Malformed("fold without header".into()));
        }
        let (k, v) = line
            .split_once(':')
            .ok_or_else(|| SipError::Malformed(line.to_string()))?;
        let key = expand_compact(k.trim()).to_ascii_lowercase();
        if key.is_empty() {
            return Err(SipError::Malformed(line.to_string()));
        }
        h.insert(key.clone(), v.trim().to_string());
        last_key = Some(key);
    }
    let _ = sep;
    Ok(h)
}

fn take_body(
    headers: &BTreeMap<String, String>,
    buf: &[u8],
    head_end: usize,
) -> Result<Vec<u8>, SipError> {
    match headers.get("content-length") {
        Some(v) => {
            let len: usize = v
                .trim()
                .parse()
                .map_err(|_| SipError::Malformed(format!("bad Content-Length {v}")))?;
            if buf.len() < head_end + len {
                return Err(SipError::IncompleteBody);
            }
            Ok(buf[head_end..head_end + len].to_vec())
        }
        None => Ok(Vec::new()),
    }
}

/// SIP errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SipError {
    Incomplete,
    IncompleteBody,
    BadUtf8,
    BadStartLine(String),
    Malformed(String),
}

impl fmt::Display for SipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Incomplete => write!(f, "incomplete SIP message"),
            Self::IncompleteBody => write!(f, "incomplete body per Content-Length"),
            Self::BadUtf8 => write!(f, "non-UTF-8 header block"),
            Self::BadStartLine(l) => write!(f, "bad start line: {l}"),
            Self::Malformed(m) => write!(f, "malformed SIP: {m}"),
        }
    }
}

impl std::error::Error for SipError {}

#[cfg(test)]
mod tests {
    use super::*;

    const INVITE: &str = "INVITE sip:bob@example.com SIP/2.0\r\nVia: SIP/2.0/UDP alice.example.com;branch=z9hG4bK1\r\nFrom: Alice <sip:alice@example.com>;tag=1\r\nTo: Bob <sip:bob@example.com>\r\nCall-ID: call-1@example.com\r\nCSeq: 1 INVITE\r\nContact: <sip:alice@192.0.2.1>\r\nMax-Forwards: 70\r\nContent-Length: 0\r\n\r\n";

    #[test]
    fn arrange_act_assert_invite_parse() {
        // Arrange / Act
        let (msg, used) = parse(INVITE.as_bytes()).unwrap();
        // Assert
        match msg {
            SipMessage::Request {
                method,
                ref request_uri,
                ..
            } => {
                assert_eq!(method, SipMethod::Invite);
                assert_eq!(request_uri, "sip:bob@example.com");
            }
            _ => panic!("expected request"),
        }
        assert_eq!(msg.header("call-id"), Some("call-1@example.com"));
        assert_eq!(msg.header("max-forwards"), Some("70"));
        assert_eq!(used, INVITE.len());
    }

    #[test]
    fn response_parse_and_class() {
        // Arrange / Act
        let wire = b"SIP/2.0 200 OK\r\nVia: SIP/2.0/UDP h\r\nFrom: <sip:a@x>\r\nTo: <sip:b@x>;tag=2\r\nCall-ID: c1\r\nCSeq: 1 INVITE\r\nContent-Length: 0\r\n\r\n";
        let (msg, _) = parse(wire).unwrap();
        // Assert
        match msg {
            SipMessage::Response { code, reason, .. } => {
                assert_eq!(code, 200);
                assert_eq!(reason, "OK");
                assert_eq!(SipClass::from_code(code), Some(SipClass::Success));
            }
            _ => panic!("expected response"),
        }
    }

    #[test]
    fn compact_headers_and_body_length() {
        // Arrange
        let wire = b"MESSAGE sip:u@x SIP/2.0\r\nl: 4\r\nc: text/plain\r\ni: abc\r\n\r\nping";
        // Act
        let (msg, used) = parse(wire).unwrap();
        // Assert
        assert_eq!(msg.header("content-length"), Some("4"));
        assert_eq!(msg.header("call-id"), Some("abc"));
        assert_eq!(msg.body(), b"ping");
        assert_eq!(used, wire.len());
    }

    #[test]
    fn malformed_and_incomplete_rejected() {
        // Arrange / Act / Assert
        assert_eq!(
            parse(b"INVITE sip:x SIP/2.0\r\n"),
            Err(SipError::Incomplete)
        );
        // Unknown method still parses as Other; missing URI is a bad start line
        let (m, _) = parse(b"GARBAGE LINE\r\n\r\n").unwrap();
        assert!(matches!(
            m,
            SipMessage::Request {
                method: SipMethod::Other,
                ..
            }
        ));
        assert!(matches!(
            parse(b"INVITE\r\n\r\n"),
            Err(SipError::BadStartLine(_))
        ));
        assert!(matches!(
            parse(b"INVITE sip:x SIP/2.0\r\nBadHeader\r\n\r\n"),
            Err(SipError::Malformed(_))
        ));
        assert_eq!(
            parse(b"INVITE sip:x SIP/2.0\r\nContent-Length: 99\r\n\r\nshort"),
            Err(SipError::IncompleteBody)
        );
    }
}
