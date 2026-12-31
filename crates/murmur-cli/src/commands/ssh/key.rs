//! The key of one connection. It is only in the memory of this process, and `ssh`
//! gets it signed over a socket, as from an ssh-agent. This one signs once.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use murmur_client::{Listener, Stream};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::Notify,
};

const KIND: &[u8] = b"ssh-ed25519";
const FAILURE: u8 = 5;
const LIST: u8 = 11;
const LISTED: u8 = 12;
const SIGN: u8 = 13;
const SIGNED: u8 = 14;
/// What a login has before the name of the user.
const LOGIN: u8 = 50;
const MAX: usize = 64 * 1024;

pub struct OneKey {
    pair: Ed25519KeyPair,
    /// `ssh` came as far as to ask for keys, so the server answered.
    was_listed: AtomicBool,
    /// The server knows the key, and `ssh` got its one signature.
    is_used: AtomicBool,
    pub used: Notify,
}

impl OneKey {
    pub fn new() -> Option<Arc<Self>> {
        Some(Arc::new(Self {
            pair: Ed25519KeyPair::generate().ok()?,
            was_listed: AtomicBool::default(),
            is_used: AtomicBool::default(),
            used: Notify::new(),
        }))
    }

    /// As in a file of public keys.
    pub fn public(&self) -> String {
        format!("ssh-ed25519 {}", STANDARD.encode(self.blob()))
    }

    pub fn was_listed(&self) -> bool {
        self.was_listed.load(Ordering::Relaxed)
    }

    pub fn is_used(&self) -> bool {
        self.is_used.load(Ordering::Relaxed)
    }

    fn blob(&self) -> Vec<u8> {
        [text(KIND), text(self.pair.public_key().as_ref())].concat()
    }

    /// Serves until it is dropped.
    pub async fn serve(self: Arc<Self>, mut listener: Listener, user: String) {
        let mut open = tokio::task::JoinSet::new();
        while let Ok(stream) = listener.accept().await {
            let (key, user) = (self.clone(), user.clone());
            open.spawn(async move { key.attend(stream, &user).await });
        }
    }

    async fn attend(&self, mut stream: Stream, user: &str) -> Option<()> {
        loop {
            let size = usize::try_from(stream.read_u32().await.ok()?).ok()?;
            if size == 0 || size > MAX {
                return None;
            }
            let mut asked = vec![0; size];
            stream.read_exact(&mut asked).await.ok()?;
            let answer = self.answer(&asked, user);
            let size = u32::try_from(answer.len()).ok()?;
            stream.write_all(&size.to_be_bytes()).await.ok()?;
            stream.write_all(&answer).await.ok()?;
            stream.flush().await.ok()?;
        }
    }

    fn answer(&self, asked: &[u8], user: &str) -> Vec<u8> {
        let answer = match asked.split_first() {
            Some((&LIST, _)) => {
                self.was_listed.store(true, Ordering::Relaxed);
                let one = 1_u32.to_be_bytes().to_vec();
                Some([vec![LISTED], one, text(&self.blob()), text(b"murmur")].concat())
            }
            Some((&SIGN, rest)) => self.sign(rest, user),
            _ => None,
        };
        answer.unwrap_or_else(|| vec![FAILURE])
    }

    /// Only for the login of this user, and only once.
    fn sign(&self, asked: &[u8], user: &str) -> Option<Vec<u8>> {
        let (key, asked) = take(asked)?;
        let (data, _flags) = take(asked)?;
        if key != self.blob() || !self.is_login(data, user) {
            return None;
        }
        if self.is_used.swap(true, Ordering::Relaxed) {
            return None;
        }
        let signature = self.pair.sign(data);
        self.used.notify_one();
        let signature = [text(KIND), text(signature.as_ref())].concat();
        Some([vec![SIGNED], text(&signature)].concat())
    }

    /// Whether this is what a client signs to log in, see RFC 4252, section 7.
    fn is_login(&self, data: &[u8], user: &str) -> bool {
        let read = || {
            let (_session, rest) = take(data)?;
            let rest = rest.strip_prefix(&[LOGIN])?;
            let (name, rest) = take(rest)?;
            let (service, rest) = take(rest)?;
            let (method, rest) = take(rest)?;
            let (kind, rest) = take(rest.strip_prefix(&[1])?)?;
            let (key, _) = take(rest)?;
            Some(
                name == user.as_bytes()
                    && service == b"ssh-connection"
                    && method.starts_with(b"publickey")
                    && kind == KIND
                    && key == self.blob(),
            )
        };
        read().unwrap_or(false)
    }
}

/// Bytes with their length before them.
fn text(bytes: &[u8]) -> Vec<u8> {
    // Nothing here is ever that long.
    let size = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    [&size.to_be_bytes(), bytes].concat()
}

fn take(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (size, rest) = bytes.split_first_chunk::<4>()?;
    rest.split_at_checked(usize::try_from(u32::from_be_bytes(*size)).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login(key: &OneKey, user: &str) -> Vec<u8> {
        let data = [
            text(&[7; 32]),
            vec![LOGIN],
            text(user.as_bytes()),
            text(b"ssh-connection"),
            text(b"publickey"),
            vec![1],
            text(KIND),
            text(&key.blob()),
        ];
        let flags = 0_u32.to_be_bytes().to_vec();
        [vec![SIGN], text(&key.blob()), text(&data.concat()), flags].concat()
    }

    #[test]
    fn it_signs_one_login_of_one_user() {
        let key = OneKey::new().unwrap();
        assert!(
            key.public()
                .starts_with("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI")
        );
        assert_eq!(key.answer(&[LIST], "ana")[0], LISTED);
        assert_eq!(key.answer(&login(&key, "root"), "ana"), [FAILURE]);
        assert!(!key.is_used());
        assert_eq!(key.answer(&login(&key, "ana"), "ana")[0], SIGNED);
        assert_eq!(key.answer(&login(&key, "ana"), "ana"), [FAILURE]);
    }

    #[test]
    fn it_signs_nothing_else() {
        let key = OneKey::new().unwrap();
        let other = OneKey::new().unwrap();
        // A signature of a file, a key that is not its own, and pieces.
        let file = [text(&key.blob()), text(b"SSHSIG\0\0\0\x04file")].concat();
        let good = login(&key, "ana");
        for bad in [
            [vec![SIGN], file, vec![0; 4]].concat(),
            login(&other, "ana"),
            good[..good.len() / 2].to_vec(),
            vec![SIGN, 255, 255, 255, 255],
            vec![17, 0],
            vec![],
        ] {
            assert_eq!(key.answer(&bad, "ana"), [FAILURE]);
        }
        assert!(!key.is_used());
    }
}
