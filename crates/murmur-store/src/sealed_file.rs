//! One encrypted file that is written from the beginning to the end, for backups.
//!
//! The head tells how to get the key from a password, and has a hash of itself. So a wrong
//! password and a damaged head are two different errors. After it come pieces of one size.
//! Each is sealed with its number and with whether it is the last one. So a file that was
//! cut, that got something more, or in which two pieces changed places does not open.

use std::io::{self, ErrorKind, Read, Write};

use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use zeroize::Zeroizing;

use crate::{StoreError, blobs::random};

const MAGIC: &[u8; 14] = b"murmur-backup\0";
/// Raised when older versions of murmur cannot read the file.
const FORMAT: u8 = 1;
const SUM: usize = 16;
const HEAD: usize = MAGIC.len() + 1 + 16 + 16 + 16 + SUM;
const PIECE: usize = 256 * 1024;
const TAG: usize = 16;

/// What the key of a file is made from, beside the password. It is no secret.
pub type Seed = [u8; 16];

type Key = Zeroizing<[u8; 32]>;

fn damaged() -> StoreError {
    StoreError::Damaged("the file was cut or changed".into())
}

/// Shows that a key is the right one. It tells nothing that the pieces do not tell too.
fn check(key: &[u8; 32], id: &[u8; 16]) -> [u8; 16] {
    let whole = blake3::keyed_hash(key, &[b"murmur backup check", id.as_slice()].concat());
    first(whole.as_bytes())
}

fn first(whole: &[u8; 32]) -> [u8; 16] {
    let mut part = [0; 16];
    part.copy_from_slice(&whole[..16]);
    part
}

struct Pieces {
    cipher: XChaCha20Poly1305,
    id: [u8; 16],
    next: u64,
}

impl Pieces {
    fn new(key: &[u8; 32], id: [u8; 16]) -> Self {
        Self {
            cipher: XChaCha20Poly1305::new(key.into()),
            id,
            next: 0,
        }
    }

    /// No two pieces under one key have the same nonce: the ID is random for each file.
    fn nonce(&mut self) -> XNonce {
        let mut nonce = [0; 24];
        nonce[..16].copy_from_slice(&self.id);
        nonce[16..].copy_from_slice(&self.next.to_le_bytes());
        self.next += 1;
        XNonce::from(nonce)
    }

    fn seal(&mut self, piece: &[u8], is_last: bool) -> io::Result<Vec<u8>> {
        let payload = Payload {
            msg: piece,
            aad: &[u8::from(is_last)],
        };
        let nonce = self.nonce();
        let sealed = self.cipher.encrypt(&nonce, payload);
        sealed.map_err(|_| io::Error::other("encryption failed"))
    }

    fn open(&mut self, sealed: &[u8], is_last: bool) -> Option<Vec<u8>> {
        let payload = Payload {
            msg: sealed,
            aad: &[u8::from(is_last)],
        };
        let nonce = self.nonce();
        self.cipher.decrypt(&nonce, payload).ok()
    }
}

/// Writes one. Without `finish` it is no complete file.
pub struct SealedFile<W> {
    to: W,
    pieces: Pieces,
    piece: Zeroizing<Vec<u8>>,
}

impl<W: Write> SealedFile<W> {
    /// `key` was made from a password and `seed`.
    pub fn begin(mut to: W, seed: &Seed, key: &[u8; 32]) -> Result<Self, StoreError> {
        let id = random::<16>()?;
        let mut head = Vec::with_capacity(HEAD);
        head.extend_from_slice(MAGIC);
        head.push(FORMAT);
        head.extend_from_slice(seed);
        head.extend_from_slice(&id);
        head.extend_from_slice(&check(key, &id));
        let sum = first(blake3::hash(&head).as_bytes());
        head.extend_from_slice(&sum);
        to.write_all(&head)?;
        Ok(Self {
            to,
            pieces: Pieces::new(key, id),
            piece: Zeroizing::new(Vec::with_capacity(PIECE)),
        })
    }

    /// Writes the last piece, and returns where it all went.
    pub fn finish(mut self) -> Result<W, StoreError> {
        let sealed = self.pieces.seal(&self.piece, true)?;
        self.to.write_all(&sealed)?;
        self.to.flush()?;
        Ok(self.to)
    }
}

impl<W: Write> Write for SealedFile<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        // A full piece waits until it is known that it is not the last one.
        if self.piece.len() == PIECE && !bytes.is_empty() {
            let sealed = self.pieces.seal(&self.piece, false)?;
            self.to.write_all(&sealed)?;
            self.piece.clear();
        }
        let taken = bytes.len().min(PIECE - self.piece.len());
        self.piece.extend_from_slice(&bytes[..taken]);
        Ok(taken)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Reads one. What it gives was checked, but only the end shows that nothing is missing:
/// read to it before you use anything.
pub struct SealedReader<R> {
    from: R,
    pieces: Pieces,
    piece: Zeroizing<Vec<u8>>,
    at: usize,
    /// Read already, to know whether the piece before is the last one.
    ahead: Vec<u8>,
    is_over: bool,
}

impl<R: Read> SealedReader<R> {
    /// `stretch` makes the key from the password that somebody typed.
    pub fn open<E: From<StoreError>>(
        mut from: R,
        stretch: impl FnOnce(&Seed) -> Result<Key, E>,
    ) -> Result<Self, E> {
        let mut head = Vec::with_capacity(HEAD);
        let read = (&mut from).take(HEAD as u64).read_to_end(&mut head);
        read.map_err(StoreError::from)?;
        let (seed, id, expected) = parse(&head)?;
        let key = stretch(&seed)?;
        if check(&key, &id) != expected {
            return Err(StoreError::WrongKey.into());
        }
        let mut reader = Self {
            from,
            pieces: Pieces::new(&key, id),
            piece: Zeroizing::default(),
            at: 0,
            ahead: Vec::new(),
            is_over: false,
        };
        reader.ahead = reader.sealed().map_err(StoreError::from)?;
        Ok(reader)
    }

    fn sealed(&mut self) -> io::Result<Vec<u8>> {
        let mut sealed = Vec::with_capacity(PIECE + TAG);
        (&mut self.from)
            .take((PIECE + TAG) as u64)
            .read_to_end(&mut sealed)?;
        Ok(sealed)
    }

    fn advance(&mut self) -> io::Result<()> {
        let next = self.sealed()?;
        let sealed = std::mem::replace(&mut self.ahead, next);
        self.is_over = self.ahead.is_empty();
        let piece = self.pieces.open(&sealed, self.is_over);
        let piece = piece.ok_or_else(|| io::Error::new(ErrorKind::InvalidData, damaged()))?;
        self.piece = Zeroizing::new(piece);
        self.at = 0;
        Ok(())
    }
}

fn parse(head: &[u8]) -> Result<(Seed, [u8; 16], [u8; 16]), StoreError> {
    let Some(rest) = head.strip_prefix(MAGIC.as_slice()) else {
        return Err(StoreError::Unreadable("it is no backup of murmur".into()));
    };
    let Some((body, sum)) = head.split_last_chunk::<SUM>() else {
        return Err(damaged());
    };
    if head.len() != HEAD || first(blake3::hash(body).as_bytes()) != *sum {
        return Err(damaged());
    }
    if rest.first() != Some(&FORMAT) {
        return Err(StoreError::OtherFormat);
    }
    let part = |number: usize| {
        let mut part = [0; 16];
        let from = 1 + 16 * number;
        part.copy_from_slice(&rest[from..from + 16]);
        part
    };
    Ok((part(0), part(1), part(2)))
}

impl<R: Read> Read for SealedReader<R> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        while self.at == self.piece.len() {
            if self.is_over {
                return Ok(0);
            }
            self.advance()?;
        }
        let taken = into.len().min(self.piece.len() - self.at);
        into[..taken].copy_from_slice(&self.piece[self.at..self.at + taken]);
        self.at += taken;
        Ok(taken)
    }
}

impl StoreError {
    /// What a reader of a sealed file really said.
    pub fn of_reading(error: io::Error) -> Self {
        let inner = error
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<Self>());
        match (inner, error.kind()) {
            (Some(inner), _) => inner.clone(),
            (None, ErrorKind::UnexpectedEof) => damaged(),
            (None, _) => error.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    const KEY: [u8; 32] = [7; 32];

    fn sealed(content: &[u8]) -> Vec<u8> {
        let mut file = SealedFile::begin(Vec::new(), &[1; 16], &KEY).unwrap();
        file.write_all(content).unwrap();
        file.finish().unwrap()
    }

    fn read(file: &[u8], key: [u8; 32]) -> Result<Vec<u8>, StoreError> {
        let mut reader = SealedReader::open::<StoreError>(file, |_| Ok(Zeroizing::new(key)))?;
        let mut content = Vec::new();
        reader
            .read_to_end(&mut content)
            .map_err(StoreError::of_reading)?;
        Ok(content)
    }

    #[test]
    fn what_goes_in_comes_out_at_every_size() {
        for size in [0, 1, PIECE - 1, PIECE, PIECE + 1, 2 * PIECE, 2 * PIECE + 9] {
            let content: Vec<u8> = (0..size).map(|at| (at % 251) as u8).collect();
            assert_eq!(read(&sealed(&content), KEY).unwrap(), content, "{size}");
        }
    }

    #[test]
    fn a_wrong_password_is_no_damage() {
        assert_eq!(read(&sealed(b"x"), [8; 32]), Err(StoreError::WrongKey));
    }

    #[test]
    fn one_changed_byte_at_any_place_is_damage() {
        let file = sealed(b"a few words");
        for at in 0..file.len() {
            for bit in [1, 0x80] {
                let mut changed = file.clone();
                changed[at] ^= bit;
                let found = read(&changed, KEY);
                let is_seen = matches!(
                    found,
                    Err(StoreError::Damaged(_) | StoreError::Unreadable(_))
                );
                assert!(is_seen, "{at}: {found:?}");
            }
        }
    }

    #[test]
    fn a_file_that_was_cut_or_got_more_is_damage() {
        let file = sealed(&vec![3; 2 * PIECE + 5]);
        let ends = [0, 5, HEAD - 1, HEAD, HEAD + 1];
        let pieces = [HEAD + PIECE + TAG, HEAD + 2 * (PIECE + TAG), file.len() - 1];
        for end in ends.into_iter().chain(pieces) {
            assert!(read(&file[..end], KEY).is_err(), "cut at {end}");
        }
        for more in [&b"x"[..], &[0; 16], &[0; PIECE + TAG]] {
            let longer = [file.as_slice(), more].concat();
            assert!(read(&longer, KEY).is_err(), "{} more", more.len());
        }
    }

    #[test]
    fn pieces_keep_their_places() {
        let file = sealed(&vec![3; 3 * PIECE]);
        let size = PIECE + TAG;
        let mut swapped = file.clone();
        swapped[HEAD..HEAD + size].copy_from_slice(&file[HEAD + size..HEAD + 2 * size]);
        swapped[HEAD + size..HEAD + 2 * size].copy_from_slice(&file[HEAD..HEAD + size]);
        assert!(read(&swapped, KEY).is_err());
    }
}
