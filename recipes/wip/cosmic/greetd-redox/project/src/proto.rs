//! The greetd IPC wire protocol, written from its published description: every message is a
//! 4 byte length (native endian) followed by that many bytes of JSON.

use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize};

/// Largest message accepted (a start_session with a big environment stays far below this).
pub const MAX_MESSAGE: usize = 1 << 20;

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    CreateSession { username: String },
    PostAuthMessageResponse { response: Option<String> },
    StartSession { cmd: Vec<String>, #[serde(default)] env: Vec<String> },
    CancelSession,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum AuthMessageType {
    Visible,
    Secret,
    Info,
    Error,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ErrorType {
    Error,
    AuthError,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Response {
    Success,
    Error { error_type: ErrorType, description: String },
    AuthMessage { auth_message_type: AuthMessageType, auth_message: String },
}

/// Client side: send a request and read the answer.
#[allow(dead_code)]
pub fn call(s: &mut (impl Read + Write), req: &Request) -> io::Result<Response> {
    let body = serde_json::to_vec(req).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    s.write_all(&(body.len() as u32).to_ne_bytes())?;
    s.write_all(&body)?;
    s.flush()?;
    let mut len = [0u8; 4];
    s.read_exact(&mut len)?;
    let mut buf = vec![0u8; u32::from_ne_bytes(len) as usize];
    s.read_exact(&mut buf)?;
    serde_json::from_slice(&buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Reads one request; Ok(None) at a clean end of stream.
pub fn read_request(r: &mut impl Read) -> io::Result<Option<Request>> {
    let mut len = [0u8; 4];
    match r.read_exact(&mut len) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_ne_bytes(len) as usize;
    if len > MAX_MESSAGE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "message too large"));
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)?;
    serde_json::from_slice(&buf)
        .map(Some)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn write_response(w: &mut impl Write, resp: &Response) -> io::Result<()> {
    let body = serde_json::to_vec(resp).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    w.write_all(&(body.len() as u32).to_ne_bytes())?;
    w.write_all(&body)?;
    w.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(json: &str) -> Vec<u8> {
        let mut v = (json.len() as u32).to_ne_bytes().to_vec();
        v.extend_from_slice(json.as_bytes());
        v
    }

    #[test]
    fn parses_requests() {
        let mut c = io::Cursor::new(frame(r#"{"type":"create_session","username":"user"}"#));
        assert_eq!(read_request(&mut c).unwrap(), Some(Request::CreateSession { username: "user".into() }));
        let mut c = io::Cursor::new(frame(r#"{"type":"post_auth_message_response","response":null}"#));
        assert_eq!(read_request(&mut c).unwrap(), Some(Request::PostAuthMessageResponse { response: None }));
        let mut c = io::Cursor::new(frame(r#"{"type":"start_session","cmd":["a","b"],"env":["X=1"]}"#));
        assert_eq!(
            read_request(&mut c).unwrap(),
            Some(Request::StartSession { cmd: vec!["a".into(), "b".into()], env: vec!["X=1".into()] })
        );
        let mut c = io::Cursor::new(frame(r#"{"type":"cancel_session"}"#));
        assert_eq!(read_request(&mut c).unwrap(), Some(Request::CancelSession));
        assert_eq!(read_request(&mut io::Cursor::new(Vec::new())).unwrap(), None);
    }

    #[test]
    fn writes_responses() {
        let mut out = Vec::new();
        write_response(&mut out, &Response::AuthMessage {
            auth_message_type: AuthMessageType::Secret,
            auth_message: "Password: ".into(),
        })
        .unwrap();
        let n = u32::from_ne_bytes(out[..4].try_into().unwrap()) as usize;
        assert_eq!(&out[4..], &out[4..4 + n]);
        assert_eq!(
            std::str::from_utf8(&out[4..]).unwrap(),
            r#"{"type":"auth_message","auth_message_type":"secret","auth_message":"Password: "}"#
        );
        let mut out = Vec::new();
        write_response(&mut out, &Response::Error { error_type: ErrorType::AuthError, description: "x".into() }).unwrap();
        assert_eq!(
            std::str::from_utf8(&out[4..]).unwrap(),
            r#"{"type":"error","error_type":"auth_error","description":"x"}"#
        );
        let mut out = Vec::new();
        write_response(&mut out, &Response::Success).unwrap();
        assert_eq!(std::str::from_utf8(&out[4..]).unwrap(), r#"{"type":"success"}"#);
    }
}
