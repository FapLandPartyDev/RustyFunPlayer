//! Per-user credentials in the operating system's native credential store.

use keyring::{Entry, Error};
const SERVICE: &str = "io.github.faplandpartydev.RustyFunPlayer";
/// The service of credentials saved before the rename from MultiFunPlayer.
const LEGACY_SERVICE: &str = "io.github.yoooi0.MultiFunPlayer";

/// An account name includes the application configuration profile and the
/// connection endpoint. It never contains a password.
#[derive(Clone, Debug)]
pub struct CredentialSlot(String);

impl CredentialSlot {
    pub fn new(account: String) -> Self {
        Self(account)
    }

    pub fn load(&self) -> keyring::Result<Option<String>> {
        match Entry::new(SERVICE, &self.0)?.get_password() {
            Ok(password) => Ok(Some(password)),
            Err(Error::NoEntry) => self.adopt_legacy(),
            Err(error) => Err(error),
        }
    }

    /// Moves a credential from the legacy service to the current one.
    fn adopt_legacy(&self) -> keyring::Result<Option<String>> {
        let legacy = Entry::new(LEGACY_SERVICE, &self.0)?;
        let password = match legacy.get_password() {
            Ok(password) => password,
            Err(Error::NoEntry) => return Ok(None),
            Err(error) => return Err(error),
        };
        Entry::new(SERVICE, &self.0)?.set_password(&password)?;
        match legacy.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => {}
            Err(error) => log::warn!("Cannot delete the legacy credential: {error}"),
        }
        Ok(Some(password))
    }

    pub fn save(&self, password: &str) -> keyring::Result<()> {
        let entry = Entry::new(SERVICE, &self.0)?;
        if password.is_empty() {
            match entry.delete_credential() {
                Ok(()) | Err(Error::NoEntry) => Ok(()),
                Err(error) => Err(error),
            }
        } else {
            entry.set_password(password)
        }
    }
}
