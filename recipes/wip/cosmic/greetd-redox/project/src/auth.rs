//! Authentication backends: `RedoxUsers` (the same path as orblogin: /etc/passwd + /etc/shadow through
//! redox_users) and a fixed table for tests.

use redox_users::{All, AllUsers, Config};

/// What the daemon needs from the user database.
pub trait Auth: Send + Sync {
    /// Does the account exist, and has it an empty password (no prompt needed)?
    fn lookup(&self, user: &str) -> Option<Lookup>;
    fn verify(&self, user: &str, password: &str) -> bool;
}

pub struct Lookup {
    pub blank_password: bool,
}

pub struct RedoxUsers;

impl Auth for RedoxUsers {
    fn lookup(&self, user: &str) -> Option<Lookup> {
        let all = AllUsers::authenticator(Config::default()).ok()?;
        let u = all.get_by_name(user)?;
        Some(Lookup { blank_password: u.is_passwd_blank() })
    }

    fn verify(&self, user: &str, password: &str) -> bool {
        match AllUsers::authenticator(Config::default()) {
            Ok(all) => all.get_by_name(user).is_some_and(|u| u.verify_passwd(password)),
            Err(_) => false,
        }
    }
}

/// Resolved account data for starting a session.
pub struct Account {
    pub user: String,
    pub uid: u32,
    pub gid: u32,
    pub home: String,
    pub shell: String,
}

pub fn account(user: &str) -> Option<Account> {
    let all = AllUsers::basic(Config::default()).ok()?;
    let u = all.get_by_name(user)?;
    Some(Account {
        user: u.user.clone(),
        uid: u.uid as u32,
        gid: u.gid as u32,
        home: u.home.clone(),
        shell: u.shell.clone(),
    })
}
