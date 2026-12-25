//! A minimal greeter for tests: `greetctl USER PASSWORD CMD [ARGS...]` runs the greetd login flow on $GREETD_SOCK
//! (create_session, password, start_session) and exits; greetd then starts the session.

#[allow(dead_code)]
mod proto;

use std::os::unix::net::UnixStream;

use proto::{call, AuthMessageType, Request, Response};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 3 {
        eprintln!("usage: greetctl USER PASSWORD CMD [ARGS...]");
        std::process::exit(2);
    }
    let sock = std::env::var("GREETD_SOCK").expect("greetctl: GREETD_SOCK is not set");
    let mut s = UnixStream::connect(&sock).expect("greetctl: connect");
    let mut r = call(&mut s, &Request::CreateSession { username: a[0].clone() }).expect("greetctl: create_session");
    loop {
        match r {
            Response::AuthMessage { auth_message_type, auth_message } => {
                eprintln!("greetctl: {auth_message_type:?}: {auth_message}");
                let response = matches!(auth_message_type, AuthMessageType::Secret | AuthMessageType::Visible)
                    .then(|| a[1].clone());
                r = call(&mut s, &Request::PostAuthMessageResponse { response }).expect("greetctl: response");
            }
            Response::Success => break,
            Response::Error { description, .. } => {
                eprintln!("greetctl: login failed: {description}");
                std::process::exit(1);
            }
        }
    }
    match call(&mut s, &Request::StartSession { cmd: a[2..].to_vec(), env: vec![] }).expect("greetctl: start_session") {
        Response::Success => eprintln!("greetctl: session accepted"),
        other => {
            eprintln!("greetctl: start_session: {other:?}");
            std::process::exit(1);
        }
    }
}
