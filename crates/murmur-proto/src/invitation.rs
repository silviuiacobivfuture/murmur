//! What another Human types to join a room: one line, made of letters and
//! digits that cannot be mistaken for each other.

use std::{
    fmt,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    str::FromStr,
};

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::{Secret, decode, encode};

const PREFIX: &str = "murmur-";
/// Crockford's alphabet, without I, L, O and U.
const DIGITS: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
/// Far longer than any real one.
const MAX_LENGTH: usize = 400;

/// What a code consists of, in this order. The page reads the first one too.
type Parts = (bool, bool, Vec<u8>, u16, [u8; 16], [u8; 8], [u8; 16]);

/// Whoever has it can join once, as a new Human or as the one who made it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invitation {
    /// The machine that made it, which has to be online.
    pub through: SocketAddr,
    #[serde(rename = "session")]
    pub room: [u8; 16],
    /// Tells apart the open invitations of that machine.
    pub id: [u8; 8],
    pub secret: [u8; 16],
    /// Whoever uses it becomes a machine of the Human who made it, who can then
    /// decide for its agents. Otherwise they are a new Human.
    pub is_own: bool,
}

impl fmt::Debug for Invitation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Invitation(..)")
    }
}

impl Invitation {
    /// The part that proves it, as the password in the exchange.
    pub fn password(&self) -> Secret {
        Secret(to_text(&self.secret))
    }

    /// The whole code. Not `Display`, so that it cannot get into a log by
    /// accident.
    pub fn code(&self) -> Secret {
        let (ip, port) = (self.through.ip(), self.through.port());
        let (is_v6, ip) = match ip {
            IpAddr::V4(ip) => (false, ip.octets().to_vec()),
            IpAddr::V6(ip) => (true, ip.octets().to_vec()),
        };
        let parts = (
            self.is_own,
            is_v6,
            ip,
            port,
            self.room,
            self.id,
            self.secret,
        );
        // These types always encode.
        let mut bytes = Zeroizing::new(encode(&parts).unwrap_or_default());
        // Finds mistyped ones before anything is sent.
        let sum = check(&bytes);
        bytes.extend(sum);
        Secret(format!("{PREFIX}{}", to_text(&bytes)))
    }
}

/// CRC-16. Notices every single wrong or swapped letter.
fn check(bytes: &[u8]) -> [u8; 2] {
    let mix = |sum: u16, byte: &u8| {
        (0..8).fold(sum ^ (u16::from(*byte) << 8), |sum, _| {
            (sum << 1) ^ if sum & 0x8000 == 0 { 0 } else { 0x1021 }
        })
    };
    bytes.iter().fold(0xffff, mix).to_be_bytes()
}

fn to_text(bytes: &[u8]) -> String {
    let mut text = String::new();
    let (mut held, mut bits) = (0_u32, 0);
    for byte in bytes {
        held = (held << 8) | u32::from(*byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            text.push(char::from(DIGITS[(held >> bits) as usize & 31]));
        }
        held &= (1 << bits) - 1;
    }
    if bits > 0 {
        text.push(char::from(DIGITS[(held << (5 - bits)) as usize & 31]));
    }
    text
}

fn from_text(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let (mut held, mut bits) = (0_u32, 0);
    for letter in text.bytes() {
        let letter = match letter.to_ascii_lowercase() {
            b'o' => b'0',
            b'i' | b'l' => b'1',
            other => other,
        };
        let digit = DIGITS.iter().position(|known| *known == letter)?;
        held = (held << 5) | digit as u32;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    (held == 0).then_some(bytes)
}

/// The text is no invitation, or was not copied completely.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidInvitation;

impl FromStr for Invitation {
    type Err = InvalidInvitation;

    fn from_str(typed: &str) -> Result<Self, InvalidInvitation> {
        // Chat programs break long lines.
        let text: String = typed.split_whitespace().collect();
        if text.len() > MAX_LENGTH || !text.is_ascii() {
            return Err(InvalidInvitation);
        }
        let start = text.get(..PREFIX.len()).ok_or(InvalidInvitation)?;
        if !start.eq_ignore_ascii_case(PREFIX) {
            return Err(InvalidInvitation);
        }
        let mut bytes = from_text(&text[PREFIX.len()..]).ok_or(InvalidInvitation)?;
        let length = bytes.len().checked_sub(2).ok_or(InvalidInvitation)?;
        let sum = bytes.split_off(length);
        if sum != check(&bytes) {
            return Err(InvalidInvitation);
        }
        let parts: Parts = decode(&bytes).map_err(|_| InvalidInvitation)?;
        let (is_own, is_v6, ip, port, room, id, secret) = parts;
        let ip: IpAddr = if is_v6 {
            let octets: [u8; 16] = ip.try_into().map_err(|_| InvalidInvitation)?;
            Ipv6Addr::from(octets).into()
        } else {
            let octets: [u8; 4] = ip.try_into().map_err(|_| InvalidInvitation)?;
            Ipv4Addr::from(octets).into()
        };
        Ok(Self {
            through: (ip, port).into(),
            room,
            id,
            secret,
            is_own,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invitation(through: &str) -> Invitation {
        Invitation {
            through: through.parse().unwrap(),
            room: [7; 16],
            id: [0xfe; 8],
            secret: std::array::from_fn(|n| n as u8 * 17),
            is_own: through.starts_with('['),
        }
    }

    #[test]
    fn a_code_survives_being_copied_by_people() {
        for through in ["100.64.0.7:47800", "[fd7a::9]:1"] {
            let invitation = invitation(through);
            let code = invitation.code().0;
            assert!(code.len() < 120, "{code}");
            let upper = code.to_uppercase();
            let broken = format!("  {}\n  {} ", &code[..30], &code[30..]);
            for typed in [&code, &upper, &broken] {
                assert_eq!(typed.parse(), Ok(invitation.clone()));
            }
        }
    }

    #[test]
    fn a_mistyped_or_cut_code_is_noticed() {
        let code = invitation("100.64.0.7:47800").code().0;
        for end in 0..code.len() {
            assert!(code[..end].parse::<Invitation>().is_err(), "{end}");
        }
        for (at, _) in code.char_indices().skip(PREFIX.len()) {
            let old = &code[at..=at];
            let new = if old == "7" { "8" } else { "7" };
            let typed = format!("{}{new}{}", &code[..at], &code[at + 1..]);
            assert!(typed.parse::<Invitation>().is_err(), "{typed}");
        }
        for other in ["", "murmur-", "correct horse", "murmur-é", "murmur-uuuu"] {
            assert!(other.parse::<Invitation>().is_err());
        }
    }

    #[test]
    fn it_does_not_show_up_in_logs() {
        let shown = format!("{:?}", invitation("100.64.0.7:47800"));
        assert_eq!(shown, "Invitation(..)");
    }
}
