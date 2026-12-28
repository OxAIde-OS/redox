//! One greeter connection: the greetd request/response state machine.

use std::io::{Read, Write};
use std::sync::Mutex;

use crate::auth::Auth;
use crate::proto::{read_request, write_response, AuthMessageType, ErrorType, Request, Response};

/// A session the greeter asked for; started when the greeter exits.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingSession {
    pub user: String,
    pub cmd: Vec<String>,
    pub env: Vec<String>,
}

#[derive(Debug, PartialEq)]
enum State {
    Idle,
    /// Waiting for the password of this user (the account may not exist; that is only found out at the end).
    Password(String),
    Authenticated(String),
}

fn err(error_type: ErrorType, description: &str) -> Response {
    Response::Error { error_type, description: description.to_string() }
}

pub struct Conn<'a> {
    auth: &'a dyn Auth,
    state: State,
    pending: &'a Mutex<Option<PendingSession>>,
    /// Accounts with an empty password log in without a prompt (`--autologin-blank`); by default they get the prompt too.
    skip_blank: bool,
}

impl<'a> Conn<'a> {
    pub fn new(auth: &'a dyn Auth, pending: &'a Mutex<Option<PendingSession>>, skip_blank: bool) -> Self {
        Conn { auth, state: State::Idle, pending, skip_blank }
    }

    pub fn handle(&mut self, req: Request) -> Response {
        match req {
            Request::CreateSession { username } => {
                if self.state != State::Idle {
                    return err(ErrorType::Error, "a session is already being created");
                }
                match self.auth.lookup(&username) {
                    Some(l) if l.blank_password && self.skip_blank => {
                        self.state = State::Authenticated(username);
                        Response::Success
                    }
                    // An unknown user gets the same prompt (and fails after it) so names are not revealed.
                    _ => {
                        self.state = State::Password(username);
                        Response::AuthMessage {
                            auth_message_type: AuthMessageType::Secret,
                            auth_message: "Password: ".to_string(),
                        }
                    }
                }
            }
            Request::PostAuthMessageResponse { response } => match std::mem::replace(&mut self.state, State::Idle) {
                State::Password(user) => {
                    let ok = response.as_deref().is_some_and(|p| self.auth.verify(&user, p));
                    if ok {
                        self.state = State::Authenticated(user);
                        Response::Success
                    } else {
                        err(ErrorType::AuthError, "Authentication failed")
                    }
                }
                other => {
                    self.state = other;
                    err(ErrorType::Error, "no authentication message is pending")
                }
            },
            Request::StartSession { cmd, env } => match &self.state {
                State::Authenticated(user) if !cmd.is_empty() => {
                    *self.pending.lock().unwrap() = Some(PendingSession { user: user.clone(), cmd, env });
                    Response::Success
                }
                State::Authenticated(_) => err(ErrorType::Error, "empty command"),
                _ => err(ErrorType::Error, "not authenticated"),
            },
            Request::CancelSession => {
                self.state = State::Idle;
                *self.pending.lock().unwrap() = None;
                Response::Success
            }
        }
    }
}

/// Serve one client until it closes the connection.
pub fn serve<S: Read + Write>(
    mut stream: S,
    auth: &dyn Auth,
    pending: &Mutex<Option<PendingSession>>,
    skip_blank: bool,
) {
    let mut conn = Conn::new(auth, pending, skip_blank);
    loop {
        match read_request(&mut stream) {
            Ok(Some(req)) => {
                if write_response(&mut stream, &conn.handle(req)).is_err() {
                    return;
                }
            }
            Ok(None) => return,
            Err(e) => {
                let _ = write_response(&mut stream, &err(ErrorType::Error, &e.to_string()));
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::Lookup;

    struct Fake;
    impl Auth for Fake {
        fn lookup(&self, user: &str) -> Option<Lookup> {
            match user {
                "user" => Some(Lookup { blank_password: false }),
                "guest" => Some(Lookup { blank_password: true }),
                _ => None,
            }
        }
        fn verify(&self, user: &str, password: &str) -> bool {
            user == "user" && password == "secret"
        }
    }

    fn run(reqs: Vec<Request>) -> (Vec<Response>, Option<PendingSession>) {
        run_with(reqs, false)
    }

    fn run_with(reqs: Vec<Request>, skip_blank: bool) -> (Vec<Response>, Option<PendingSession>) {
        let pending = Mutex::new(None);
        let mut c = Conn::new(&Fake, &pending, skip_blank);
        let out = reqs.into_iter().map(|r| c.handle(r)).collect();
        let p = pending.lock().unwrap().clone();
        (out, p)
    }

    #[test]
    fn login_flow() {
        let (out, p) = run(vec![
            Request::CreateSession { username: "user".into() },
            Request::PostAuthMessageResponse { response: Some("secret".into()) },
            Request::StartSession { cmd: vec!["cosmic".into()], env: vec![] },
        ]);
        assert!(matches!(out[0], Response::AuthMessage { .. }));
        assert_eq!(out[1], Response::Success);
        assert_eq!(out[2], Response::Success);
        assert_eq!(p.unwrap().user, "user");
    }

    #[test]
    fn wrong_password_and_unknown_user() {
        let (out, p) = run(vec![
            Request::CreateSession { username: "user".into() },
            Request::PostAuthMessageResponse { response: Some("nope".into()) },
            Request::StartSession { cmd: vec!["x".into()], env: vec![] },
        ]);
        assert!(matches!(out[1], Response::Error { error_type: ErrorType::AuthError, .. }));
        assert!(matches!(out[2], Response::Error { .. }));
        assert!(p.is_none());
        let (out, _) = run(vec![
            Request::CreateSession { username: "nobody".into() },
            Request::PostAuthMessageResponse { response: Some("secret".into()) },
        ]);
        assert!(matches!(out[0], Response::AuthMessage { .. }));
        assert!(matches!(out[1], Response::Error { error_type: ErrorType::AuthError, .. }));
    }

    #[test]
    fn blank_password_skips_the_prompt_and_cancel_resets() {
        let (out, p) = run_with(vec![
            Request::CreateSession { username: "guest".into() },
            Request::StartSession { cmd: vec!["x".into()], env: vec![] },
            Request::CancelSession,
        ], true);
        assert_eq!(out[0], Response::Success);
        assert_eq!(out[1], Response::Success);
        assert!(p.is_none());
    }

    #[test]
    fn blank_password_gets_the_prompt_by_default() {
        let (out, _) = run(vec![Request::CreateSession { username: "guest".into() }]);
        assert!(matches!(out[0], Response::AuthMessage { .. }));
    }
}
