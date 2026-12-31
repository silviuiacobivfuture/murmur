//! What the trial needs of `murmur-cert`, and how it is kept between two starts.
//! The key of the authority is gone before anything is written.

use std::net::IpAddr;

use base64::{Engine, engine::general_purpose::STANDARD};
use murmur_cert::{Authority, Key, Place};
use serde::{Deserialize, Serialize};

use crate::{Fallible, push};

/// Only for documentation, so nothing is there.
const FOREIGN: &str = "203.0.113.7";
const TITLE: &str = "murmur trial";
const ABOUT: &str =
    "Lets this phone trust the trial page of murmur on one address. Remove it after the trial.";

/// What a restart needs. Everything is base64 of DER.
#[derive(Serialize, Deserialize)]
pub struct Trial {
    pub address: IpAddr,
    pub name: Option<String>,
    pub ca: String,
    pub inside: Signed,
    /// Also valid for an address that the authority must not sign for.
    pub outside: Signed,
    /// Signs what is sent to the push services.
    pub push_key: String,
}

#[derive(Serialize, Deserialize)]
pub struct Signed {
    pub certificate: String,
    pub key: String,
}

impl Trial {
    pub fn new(address: IpAddr, name: Option<&str>) -> Fallible<Self> {
        let place = Place::new(address, name);
        let authority = Authority::new(std::slice::from_ref(&place))?;
        let foreign = Place::new(FOREIGN.parse()?, None);
        Ok(Self {
            address,
            ca: STANDARD.encode(authority.certificate()),
            inside: sign(&authority, std::slice::from_ref(&place))?,
            outside: sign(&authority, &[place.clone(), foreign])?,
            name: place.name,
            push_key: STANDARD.encode(push::new_key()?),
        })
    }

    pub fn ca(&self) -> Fallible<Vec<u8>> {
        Ok(STANDARD.decode(&self.ca)?)
    }

    pub fn fingerprint(&self) -> Fallible<String> {
        Ok(murmur_cert::fingerprint(&self.ca()?))
    }

    /// The profile that an iPhone installs.
    pub fn profile(&self) -> Fallible<String> {
        Ok(murmur_cert::profile(&self.ca()?, TITLE, ABOUT))
    }
}

fn sign(authority: &Authority, places: &[Place]) -> Fallible<Signed> {
    let key = Key::new()?;
    Ok(Signed {
        certificate: STANDARD.encode(authority.sign(&key.public(), places)?),
        key: STANDARD.encode(&*key.secret()?),
    })
}
