use std::{collections::BTreeMap, path::Path};

use rfp_adapters::storage::credentials::CredentialSlot;
use serde::{Deserialize, Serialize};

use crate::app::credentials::{
    CREDENTIAL_TIMEOUT, Detached, Interrupted, PasswordUpdate, PendingPassword, credential_slot,
};

use super::{ActionBinding, ActionValue, ShortcutSettings};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::app) struct HandyKeyRef {
    handy_key: [u8; 16],
}

impl HandyKeyRef {
    pub(in crate::app) fn new() -> Result<Self, &'static str> {
        let mut handy_key = [0; 16];
        getrandom::fill(&mut handy_key).map_err(|_| "Could not allocate a Handy key reference")?;
        Ok(Self { handy_key })
    }

    pub(in crate::app) fn identity(self) -> String {
        format!("{:032x}", u128::from_be_bytes(self.handy_key))
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::app) struct ServerKeyRef {
    server_key: [u8; 16],
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(in crate::app) enum ShortcutKeyRef {
    Handy(HandyKeyRef),
    Server(ServerKeyRef),
}

impl ShortcutKeyRef {
    fn new(name: &str) -> Result<Self, String> {
        if super::native::server_key_label(name).is_some() {
            let mut server_key = [0; 16];
            getrandom::fill(&mut server_key)
                .map_err(|_| crate::i18n::tr().msg_shortcut_key_server_reference_failed())?;
            Ok(Self::Server(ServerKeyRef { server_key }))
        } else {
            HandyKeyRef::new()
                .map(Self::Handy)
                .map_err(|_| crate::i18n::tr().msg_shortcut_key_handy_reference_failed())
        }
    }

    fn value(self) -> ActionValue {
        match self {
            Self::Handy(reference) => ActionValue::HandyKey(reference),
            Self::Server(reference) => ActionValue::ServerKey(reference),
        }
    }

    pub(in crate::app) fn slot(self, profile: &Path, action: &str) -> CredentialSlot {
        let (namespace, identity) = match self {
            Self::Handy(reference) => ("handy-shortcut", reference.identity()),
            Self::Server(reference) => (
                "server-shortcut",
                format!("{:032x}", u128::from_be_bytes(reference.server_key)),
            ),
        };
        credential_slot(namespace, profile, &format!("{action}:{identity}"))
    }

    pub(super) fn target_label(self) -> &'static str {
        match self {
            Self::Handy(_) => "Handy",
            Self::Server(_) => "Media server",
        }
    }

    pub(in crate::app) fn start_read(
        self,
        profile: &Path,
        action: &str,
        permit: tokio::sync::OwnedSemaphorePermit,
        runtime: &tokio::runtime::Handle,
    ) -> Result<tokio::task::JoinHandle<Result<String, String>>, String> {
        let slot = self.slot(profile, action);
        let target = self.target_label();
        let result = Detached::spawn("shortcut-key-load", move || {
            let result = slot
                .load()
                .map_err(|_| {
                    format!("Could not read the {target} shortcut key from the credential store")
                })
                .and_then(|key| {
                    key.filter(|key| !key.is_empty())
                        .ok_or_else(|| format!("{target} shortcut key is missing"))
                });
            drop(permit);
            result
        })
        .map_err(|_| format!("Could not start the {target} shortcut credential reader"))?;
        Ok(runtime.spawn(async move {
            match result.within(CREDENTIAL_TIMEOUT).await {
                Ok(result) => result,
                Err(Interrupted::Stopped) => {
                    Err(format!("The {target} shortcut credential reader stopped"))
                }
                Err(Interrupted::TimedOut) => {
                    Err(format!("The {target} shortcut credential store timed out"))
                }
            }
        }))
    }
}

#[derive(Default)]
pub(super) struct ShortcutKeys(BTreeMap<(String, ShortcutKeyRef), StagedKey>);

struct StagedKey {
    key: String,
    fallback: Option<ShortcutKeyRef>,
}

impl ShortcutKeys {
    pub(super) fn stage(&mut self, action: &mut ActionBinding, key: String) -> Result<(), String> {
        let reference = ShortcutKeyRef::new(&action.name)?;
        let fallback = action.shortcut_key().and_then(|previous| {
            self.0
                .remove(&(action.name.clone(), previous))
                .map_or(Some(previous), |staged| staged.fallback)
        });
        self.0.insert(
            (action.name.clone(), reference),
            StagedKey { key, fallback },
        );
        action.value = Some(reference.value());
        Ok(())
    }

    pub(super) fn get(&self, name: &str, reference: ShortcutKeyRef) -> Option<String> {
        self.0
            .get(&(name.to_owned(), reference))
            .map(|key| key.key.clone())
    }

    // Removed bindings never cause a new vault write. Retain the old reference
    // on failure when a previous settings snapshot already used that slot.
    pub(super) fn take_writes(
        &mut self,
        settings: &ShortcutSettings,
        profile: &Path,
    ) -> ShortcutKeyWrites {
        let mut staged = std::mem::take(&mut self.0);
        settings
            .buttons
            .iter()
            .flat_map(|binding| &binding.actions)
            .filter_map(|action| {
                let reference = action.shortcut_key()?;
                let key = staged.remove(&(action.name.clone(), reference))?;
                Some((
                    action.name.clone(),
                    reference,
                    key.fallback,
                    PasswordUpdate::new(reference.slot(profile, &action.name), key.key),
                ))
            })
            .collect()
    }
}

pub(in crate::app) type ShortcutKeyWrites = Vec<(
    String,
    ShortcutKeyRef,
    Option<ShortcutKeyRef>,
    PasswordUpdate,
)>;

pub(in crate::app) type PendingKeyWrites = Vec<(
    String,
    ShortcutKeyRef,
    Option<ShortcutKeyRef>,
    PendingPassword,
)>;

pub(in crate::app) fn start_writes(writes: ShortcutKeyWrites) -> PendingKeyWrites {
    writes
        .into_iter()
        .map(|(name, reference, fallback, write)| (name, reference, fallback, write.start()))
        .collect()
}

pub(in crate::app) fn finish_writes(
    pending: PendingKeyWrites,
    settings: &mut ShortcutSettings,
    runtime: &tokio::runtime::Runtime,
) -> Option<String> {
    let mut failures = BTreeMap::new();
    for (name, reference, fallback, write) in pending {
        if !matches!(write.finish(runtime), Ok(true)) {
            failures.insert((name, reference), fallback);
        }
    }
    if failures.is_empty() {
        return None;
    }
    for action in settings
        .buttons
        .iter_mut()
        .flat_map(|binding| &mut binding.actions)
    {
        if let Some(reference) = action.shortcut_key()
            && let Some(fallback) = failures.get(&(action.name.clone(), reference))
        {
            action.value = fallback.map(ShortcutKeyRef::value);
        }
    }
    let message = if failures
        .keys()
        .all(|(_, reference)| matches!(reference, ShortcutKeyRef::Handy(_)))
    {
        crate::i18n::tr().msg_shortcut_key_save_handy_failed()
    } else {
        crate::i18n::tr().msg_shortcut_key_save_failed()
    };
    Some(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{output::OutputCommand, settings::OutputKind};

    #[test]
    fn handy_key_binding_holds_only_target_scoped_metadata()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut keys = ShortcutKeys::default();
        let mut action = ActionBinding {
            name: "The Handy/1::ConnectionKey::Set".into(),
            value: None,
            enabled: true,
        };
        let fixture = "private-shortcut-fixture";
        keys.stage(&mut action, fixture.into())?;
        let reference = action.shortcut_key().ok_or("missing opaque reference")?;
        assert!(action.valid());
        assert!(!action.valid_clipboard());
        let json = serde_json::to_string(&action)?;
        assert!(!json.contains(fixture));
        assert!(!format!("{action:?}").contains(fixture));
        let restored: ActionBinding = serde_json::from_str(&json)?;
        assert!(restored.shortcut_key() == Some(reference));
        assert!(keys.get(&action.name, reference).as_deref() == Some(fixture));
        assert!(
            keys.get("The Handy/2::ConnectionKey::Set", reference)
                .is_none()
        );
        assert!(OutputCommand::SetHandyConnectionKey.supported(OutputKind::Handy));
        assert!(!OutputCommand::SetHandyConnectionKey.supported(OutputKind::Tcp));
        action.value = Some(ActionValue::Text(fixture.into()));
        assert!(!action.valid() && !action.valid_clipboard());
        Ok(())
    }

    #[test]
    fn server_key_binding_uses_a_profile_and_action_scoped_reference()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut keys = ShortcutKeys::default();
        let mut action = ActionBinding {
            name: "Plex::PlexToken::Set".into(),
            value: None,
            enabled: true,
        };
        let fixture = "server-private-fixture";
        keys.stage(&mut action, fixture.into())?;
        let reference = action
            .shortcut_key()
            .ok_or("missing server key reference")?;
        assert!(matches!(reference, ShortcutKeyRef::Server(_)));
        assert!(action.valid());
        assert!(!action.valid_clipboard());
        let json = serde_json::to_string(&action)?;
        assert!(!json.contains(fixture));
        assert!(!format!("{action:?}").contains(fixture));
        let restored: ActionBinding = serde_json::from_str(&json)?;
        assert_eq!(restored.shortcut_key(), Some(reference));
        assert_eq!(keys.get(&action.name, reference).as_deref(), Some(fixture));
        let slot = |profile, name| format!("{:?}", reference.slot(Path::new(profile), name));
        assert_ne!(slot("profile", &action.name), slot("other", &action.name));
        assert_ne!(
            slot("profile", &action.name),
            slot("profile", "Emby::ApiKey::Set")
        );
        action.name = "The Handy::ConnectionKey::Set".into();
        assert!(!action.valid());
        assert!(action.shortcut_key().is_none());
        action.name = "Jellyfin::ApiKey::Set".into();
        action.value = Some(ActionValue::Text(fixture.to_owned()));
        assert!(!action.valid());
        assert!(!action.valid_clipboard());
        Ok(())
    }
}
