//! The three-message pairing exchange: request, response, finalization.

use opaque_ke::{
    ClientLogin, ClientLoginFinishParameters, ClientRegistration,
    ClientRegistrationFinishParameters, CredentialFinalization, CredentialRequest,
    CredentialResponse, Identifiers, ServerLogin, ServerLoginParameters, ServerRegistration,
    ServerSetup,
};
use rand::rngs::OsRng;
use zeroize::Zeroizing;

use crate::{
    Bind, Context, PairError,
    pin::MIN_CHARS,
    suite::{Suite, stretcher},
};

pub const MIN_PASSWORD_CHARS: usize = 10;
const CREDENTIAL_ID: &[u8] = b"murmur-session";
const KEY_LEN: usize = 64;

/// Proof that both sides knew the password, and the key they now share.
pub struct SharedKey(Zeroizing<[u8; KEY_LEN]>);

impl SharedKey {
    fn new(bytes: &[u8]) -> Result<Self, PairError> {
        let bytes = bytes.try_into().map_err(|_| PairError::Internal)?;
        Ok(Self(Zeroizing::new(bytes)))
    }

    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

impl std::fmt::Debug for SharedKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SharedKey(..)")
    }
}

/// Lets an enrolled machine check a password without knowing it. Treat as
/// secret: whoever holds it can guess passwords offline.
pub struct Verifier {
    setup: ServerSetup<Suite>,
    record: ServerRegistration<Suite>,
}

impl Verifier {
    /// Slow by design. Run it on a blocking thread.
    pub fn create(password: &str) -> Result<Self, PairError> {
        if password.chars().count() < MIN_PASSWORD_CHARS {
            return Err(PairError::PasswordTooShort {
                minimum: MIN_PASSWORD_CHARS,
            });
        }
        Self::of(password)
    }

    /// For a PIN, which is short: whoever holds this can find the PIN from it.
    /// As slow as `create`.
    pub fn of_pin(pin: &str) -> Result<Self, PairError> {
        if pin.chars().count() < MIN_CHARS {
            return Err(PairError::PinTooShort { minimum: MIN_CHARS });
        }
        Self::of(pin)
    }

    fn of(password: &str) -> Result<Self, PairError> {
        let password = password.as_bytes();
        let setup = ServerSetup::<Suite>::new(&mut OsRng);
        let client = ClientRegistration::<Suite>::start(&mut OsRng, password)
            .map_err(|_| PairError::Internal)?;
        let server = ServerRegistration::<Suite>::start(&setup, client.message, CREDENTIAL_ID)
            .map_err(|_| PairError::Internal)?;
        let ksf = stretcher()?;
        let upload = client
            .state
            .finish(
                &mut OsRng,
                password,
                server.message,
                ClientRegistrationFinishParameters::new(Identifiers::default(), Some(&ksf)),
            )
            .map_err(|_| PairError::Internal)?;
        Ok(Self {
            setup,
            record: ServerRegistration::finish(upload.message),
        })
    }

    pub fn to_bytes(&self) -> Zeroizing<Vec<u8>> {
        let setup = Zeroizing::new(self.setup.serialize().to_vec());
        let record = self.record.serialize();
        let mut bytes = Zeroizing::new(Vec::with_capacity(4 + setup.len() + record.len()));
        bytes.extend_from_slice(&(setup.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&setup);
        bytes.extend_from_slice(&record);
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, PairError> {
        let (length, rest) = bytes.split_first_chunk().ok_or(PairError::Malformed)?;
        let (setup, record) = rest
            .split_at_checked(u32::from_le_bytes(*length) as usize)
            .ok_or(PairError::Malformed)?;
        Ok(Self {
            setup: ServerSetup::deserialize(setup).map_err(|_| PairError::Malformed)?,
            record: ServerRegistration::deserialize(record).map_err(|_| PairError::Malformed)?,
        })
    }

    /// Checks a password on this machine, by pairing with itself. Slow by
    /// design. Run it on a blocking thread.
    pub fn check(&self, password: &str) -> Result<(), PairError> {
        self.open(password).map(|_| ())
    }

    /// As `check`. Returns a secret that only this password gives, and only together
    /// with this verifier: the same one each time. Whoever holds the verifier alone does
    /// not know it, but can check a guess with it, as with the verifier itself.
    pub fn open(&self, password: &str) -> Result<Zeroizing<[u8; 32]>, PairError> {
        let nobody = murmur_core::MachineId([0; 32]);
        let context = Context {
            room: [0; 16],
            joiner: nobody,
            responder: nobody,
            channel: [0; 32],
        };
        let (joiner, request) = Joiner::start(password)?;
        let (pending, response) = self.respond(&request, &context)?;
        let (_, finalization, secret) = joiner.finish_with_secret(&response, &context)?;
        pending.finish(&finalization)?;
        Ok(secret)
    }

    /// Answers a join request, or one that needs proof.
    pub fn respond(
        &self,
        request: &[u8],
        context: &impl Bind,
    ) -> Result<(Pending, Vec<u8>), PairError> {
        let request = CredentialRequest::deserialize(request).map_err(|_| PairError::Malformed)?;
        let context = context.encode();
        let start = ServerLogin::start(
            &mut OsRng,
            &self.setup,
            Some(self.record.clone()),
            request,
            CREDENTIAL_ID,
            parameters(&context),
        )
        .map_err(|_| PairError::Malformed)?;
        let response = start.message.serialize().to_vec();
        let pending = Pending {
            state: start.state,
            context,
        };
        Ok((pending, response))
    }
}

fn parameters(context: &[u8]) -> ServerLoginParameters<'_, 'static> {
    ServerLoginParameters {
        context: Some(context),
        identifiers: Identifiers::default(),
    }
}

/// Enrolled side, waiting for proof that the joiner knew the password.
pub struct Pending {
    state: ServerLogin<Suite>,
    context: Vec<u8>,
}

impl Pending {
    pub fn finish(self, finalization: &[u8]) -> Result<SharedKey, PairError> {
        let message =
            CredentialFinalization::deserialize(finalization).map_err(|_| PairError::Malformed)?;
        let result = self
            .state
            .finish(message, parameters(&self.context))
            .map_err(|_| PairError::Rejected)?;
        SharedKey::new(&result.session_key)
    }
}

/// The machine that wants to join.
pub struct Joiner {
    state: ClientLogin<Suite>,
    password: Zeroizing<String>,
}

/// The key, the message for the other side, and what only this password gives.
type Finished = (SharedKey, Vec<u8>, Zeroizing<[u8; 32]>);

impl Joiner {
    pub fn start(password: &str) -> Result<(Self, Vec<u8>), PairError> {
        let start = ClientLogin::<Suite>::start(&mut OsRng, password.as_bytes())
            .map_err(|_| PairError::Internal)?;
        let joiner = Self {
            state: start.state,
            password: Zeroizing::new(password.to_owned()),
        };
        Ok((joiner, start.message.serialize().to_vec()))
    }

    /// Slow by design. Run it on a blocking thread.
    pub fn finish(
        self,
        response: &[u8],
        context: &impl Bind,
    ) -> Result<(SharedKey, Vec<u8>), PairError> {
        let (key, finalization, _) = self.finish_with_secret(response, context)?;
        Ok((key, finalization))
    }

    fn finish_with_secret(
        self,
        response: &[u8],
        context: &impl Bind,
    ) -> Result<Finished, PairError> {
        let response =
            CredentialResponse::deserialize(response).map_err(|_| PairError::Malformed)?;
        let context = context.encode();
        let ksf = stretcher()?;
        let result = self
            .state
            .finish(
                &mut OsRng,
                self.password.as_bytes(),
                response,
                ClientLoginFinishParameters::new(
                    Some(&context),
                    Identifiers::default(),
                    Some(&ksf),
                ),
            )
            .map_err(|_| PairError::Rejected)?;
        let key = SharedKey::new(&result.session_key)?;
        let secret = result.export_key.first_chunk().ok_or(PairError::Internal)?;
        let secret = Zeroizing::new(*secret);
        Ok((key, result.message.serialize().to_vec(), secret))
    }
}
