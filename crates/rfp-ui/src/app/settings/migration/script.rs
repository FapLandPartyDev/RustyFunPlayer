use std::path::PathBuf;

use rfp_adapters::{
    library::catalog::XbvrMatch, script_directory::ScriptLibrary,
    sources::media_server::normalize_endpoint,
};
use rfp_core::media::modifier::{DecodeType, MediaPathModifier};
use serde::Deserialize;

use super::{DesktopSettings, motion::LegacyMotion};

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub(super) struct LegacyScript {
    repositories: Option<LegacyRepositories>,
    script_libraries: Option<Vec<LegacyLibrary>>,
    media_path_modifiers: Option<Vec<LegacyModifier>>,
    #[serde(flatten)]
    motion: LegacyMotion,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct LegacyRepositories {
    local: LegacyLocal,
    stash: LegacyRemote,
    #[serde(rename = "XBVR")]
    xbvr: LegacyRemote,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct LegacyLocal {
    enabled: Option<bool>,
    script_libraries: Option<Vec<LegacyLibrary>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LegacyLibrary {
    directory: Option<PathBuf>,
    #[serde(default)]
    recursive: bool,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct LegacyRemote {
    enabled: Option<bool>,
    server_base_uri: Option<String>,
    local_match_type: Option<String>,
    dms_match_type: Option<String>,
    dms_match_axis: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "$type")]
enum LegacyModifier {
    #[serde(
        rename = "MultiFunPlayer.MediaSource.MediaResource.Modifier.ViewModels.DecodeMediaPathModifier, MultiFunPlayer"
    )]
    Decode {
        #[serde(rename = "DecodeType")]
        decode_type: Option<String>,
    },
    #[serde(
        rename = "MultiFunPlayer.MediaSource.MediaResource.Modifier.ViewModels.FindReplaceMediaPathModifier, MultiFunPlayer",
        rename_all = "PascalCase"
    )]
    FindReplace {
        find: Option<String>,
        replace: Option<String>,
        #[serde(default = "match_case")]
        match_case: bool,
        #[serde(default)]
        use_regular_expressions: bool,
    },
    #[serde(other)]
    Unsupported,
}

fn match_case() -> bool {
    true
}

impl LegacyModifier {
    fn native(self) -> Option<MediaPathModifier> {
        match self {
            Self::Decode { decode_type } => Some(MediaPathModifier::Decode {
                decode_type: match decode_type.as_deref() {
                    None | Some("UriUnescapeDataString") => DecodeType::UriUnescapeDataString,
                    Some("HttpUtilityHtmlDecode") => DecodeType::HttpUtilityHtmlDecode,
                    Some("HttpUtilityUrlDecode") => DecodeType::HttpUtilityUrlDecode,
                    _ => return None,
                },
            }),
            Self::FindReplace {
                find,
                replace,
                match_case,
                use_regular_expressions,
            } => {
                let (find, replace) = if use_regular_expressions {
                    (find?, replace?)
                } else {
                    (find.unwrap_or_default(), replace.unwrap_or_default())
                };
                Some(MediaPathModifier::find_replace_with(
                    find,
                    replace,
                    match_case,
                    use_regular_expressions,
                ))
            }
            Self::Unsupported => None,
        }
    }
}

impl LegacyRemote {
    fn apply_common(&self, enabled: &mut bool, endpoint: &mut String, match_local: &mut bool) {
        if let Some(value) = self.enabled {
            *enabled = value;
        }
        if let Some(url) = self
            .server_base_uri
            .as_deref()
            .and_then(|value| normalize_endpoint(value).ok())
        {
            *endpoint = url.into();
        }
        match self.local_match_type.as_deref() {
            Some("None") => *match_local = false,
            Some("MatchToCurrentFile") => *match_local = true,
            _ => {}
        }
    }
}

impl LegacyScript {
    pub(super) fn apply(self, settings: &mut DesktopSettings) {
        self.motion.apply(settings);
        if let Some(modifiers) = self.media_path_modifiers {
            settings.media_path_modifiers = modifiers
                .into_iter()
                .filter_map(LegacyModifier::native)
                .collect();
        }
        let LegacyRepositories { local, stash, xbvr } = self.repositories.unwrap_or_default();
        if let Some(enabled) = local.enabled {
            settings.script_repository.enabled = enabled;
        }
        if let Some(libraries) = local.script_libraries.or(self.script_libraries) {
            settings.script_repository.libraries = libraries
                .into_iter()
                .filter_map(|entry| {
                    // A drive or share from a different OS has no local mount path.
                    // Keep the original in the backup and never search it relative to the CWD.
                    let directory = entry.directory.filter(|path| path.is_absolute())?;
                    Some(ScriptLibrary {
                        directory,
                        recursive: entry.recursive,
                        static_index: false,
                    })
                })
                .collect();
        }
        let target = &mut settings.stash_repository;
        stash.apply_common(
            &mut target.enabled,
            &mut target.endpoint,
            &mut target.match_local,
        );
        match stash.dms_match_type.as_deref() {
            Some("None") => target.match_hosted = false,
            Some("MatchToAxis") => target.match_hosted = true,
            _ => {}
        }
        if let Some(axis) = stash.dms_match_axis.and_then(|axis| axis.parse().ok()) {
            target.axis = axis;
        }
        // The original ApiKey is a Windows-protected string. The profile backup
        // retains it, while the native application obtains secrets from its vault.

        let target = &mut settings.xbvr_repository;
        xbvr.apply_common(
            &mut target.enabled,
            &mut target.endpoint,
            &mut target.match_local,
        );
        target.hosted = match xbvr.dms_match_type.as_deref() {
            Some("None") => XbvrMatch::Disabled,
            Some("MatchAllUseFirst") => XbvrMatch::AllUseFirst,
            Some("MatchToCurrentFile") => XbvrMatch::CurrentFile,
            Some("MatchSelectedOnly") => XbvrMatch::SelectedOnly,
            _ => target.hosted,
        };
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, io};

    use rfp_adapters::storage::SettingsFile;

    use super::*;

    #[test]
    fn original_repository_settings_preserve_native_libraries_and_hide_credentials()
    -> io::Result<()> {
        let temporary = tempfile::tempdir()?;
        let library = temporary.path().join("Script library");
        let storage = SettingsFile::new(temporary.path().join("settings.json"));
        let original = serde_json::json!({
            "ConfigVersion": 44,
            "Script": {
              "MediaPathModifiers": [
                {
                  "$type": "MultiFunPlayer.MediaSource.MediaResource.Modifier.ViewModels.FindReplaceMediaPathModifier, MultiFunPlayer",
                  "Find": "SOURCE",
                  "Replace": "%E2%82%AC",
                  "MatchCase": false
                },
                { "$type": "Unrecognized.Type, Unrecognized" },
                {
                  "$type": "MultiFunPlayer.MediaSource.MediaResource.Modifier.ViewModels.DecodeMediaPathModifier, MultiFunPlayer",
                  "DecodeType": "UriUnescapeDataString"
                }
              ],
              "Repositories": {
                "Local": {
                    "Enabled": false,
                    "ScriptLibraries": [
                        { "Directory": library, "Recursive": true },
                        { "Directory": "relative", "Recursive": false },
                        { "Directory": null }
                    ]
                },
                "Stash": {
                    "Enabled": true,
                    "ServerBaseUri": "https://stash.example.net/catalog",
                    "ApiKey": "test-only-protected-value",
                    "LocalMatchType": "None",
                    "DmsMatchType": "MatchToAxis",
                    "DmsMatchAxis": "R0"
                },
                "XBVR": {
                    "Enabled": true,
                    "ServerBaseUri": "http://[::1]:9191/xbvr",
                    "LocalMatchType": "MatchToCurrentFile",
                    "DmsMatchType": "MatchSelectedOnly"
                }
            }}
        });
        let bytes = serde_json::to_vec(&original)?;
        let original_path = temporary.path().join("MultiFunPlayer.config.json");
        fs::write(&original_path, &bytes)?;

        let imported = DesktopSettings::load(&storage)?;
        assert_eq!(imported.media_path_modifiers.len(), 2);
        let path = imported.media_path_modifiers.iter().fold(
            rfp_core::text::ClrString::from("/data/source.wav"),
            |path, modifier| modifier.apply(path),
        );
        assert_eq!(path.as_str(), Some("/data/€.wav"));
        assert!(!imported.script_repository.enabled);
        assert_eq!(
            imported.script_repository.libraries,
            vec![ScriptLibrary {
                directory: library,
                recursive: true,
                static_index: false
            }]
        );
        assert!(imported.stash_repository.enabled);
        assert_eq!(
            imported.stash_repository.endpoint,
            "https://stash.example.net/catalog/"
        );
        assert!(!imported.stash_repository.match_local);
        assert!(imported.stash_repository.match_hosted);
        assert_eq!(imported.stash_repository.axis.to_string(), "R0");
        assert!(!imported.stash_repository.saved_key);
        assert!(imported.xbvr_repository.enabled);
        assert_eq!(imported.xbvr_repository.endpoint, "http://[::1]:9191/xbvr/");
        assert!(imported.xbvr_repository.match_local);
        assert_eq!(imported.xbvr_repository.hosted, XbvrMatch::SelectedOnly);
        let active = fs::read_to_string(storage.path())?;
        assert!(!active.contains("test-only-protected-value"));
        assert_eq!(fs::read(original_path)?, bytes);
        Ok(())
    }
}
