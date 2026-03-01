//! Settings and worker shutdown after the main window closes.

use rfp_adapters::playback::PlaybackAction;
use tokio::runtime::Runtime;

use super::{FinishedDesktop, SavedDesktop, credentials, settings, shortcuts};

impl SavedDesktop {
    /// Finish accepted settings changes before saving, with both worker joins
    /// outside GPUI. Output stops first so shutdown cannot emit further motion.
    pub fn finish(
        mut self,
        runtime: &Runtime,
    ) -> Result<FinishedDesktop, Box<dyn std::error::Error>> {
        let mut output_error = None;
        for output in &self.outputs {
            output.request_stop();
        }
        #[cfg(unix)]
        if let Some(browser) = self.pending_web.take() {
            runtime.block_on(browser.finish());
        }
        for output in self.outputs {
            if let Err(error) = output.finish(runtime) {
                output_error.get_or_insert(error);
            }
        }
        if let Some(discovery) = self.serial_discovery.take()
            && let Err(error) = runtime.block_on(discovery.finish())
        {
            output_error.get_or_insert(error);
        }
        runtime.block_on(self.plugins.finish());
        let media = self.media.take();
        let pending = self.pending_media_shutdown.take();
        let shutdown = runtime.block_on(async {
            if let Some(media) = media {
                return media.shutdown().await;
            }
            if let Some(mut pending) = pending {
                return pending
                    .wait_for(Option::is_some)
                    .await
                    .map_err(|error| error.to_string())?
                    .clone()
                    .ok_or_else(|| "Missing media shutdown result".to_owned())?;
            }
            Ok(None)
        });
        match shutdown {
            Ok(Some(mut settings)) => {
                for (mode, enabled) in self.closing_internal_modes {
                    settings.change_mode(mode, enabled);
                }
                self.settings.internal.source = settings;
            }
            Ok(None) => {}
            Err(error) => eprintln!("Cannot close media connection: {error}"),
        }
        if let Some(playback) = self.playback.take() {
            let client = playback.client();
            runtime.block_on(client.queue(PlaybackAction::Barrier)?.wait())?;
            let snapshot = client.snapshot();
            self.settings.inverted_axes = snapshot
                .axes
                .iter()
                .filter(|axis| axis.settings.invert_script)
                .map(|axis| axis.id)
                .collect();
            for axis in snapshot.axes {
                let mut settings = settings::MotionSettings::from(axis.settings.as_ref());
                settings.provider_configuration = Some(axis.provider_configuration);
                settings.looping_motion_file = axis.looping_file.as_deref().cloned();
                settings.curve_points = axis.curve_points.as_deref().map(<[_]>::to_vec);
                self.settings.motion.insert(axis.id, settings);
            }
            playback.shutdown()?;
        }
        // Start every credential write before waiting: each deadline is
        // anchored at its start, so a locked vault delays shutdown by at most
        // one credential timeout rather than one per credential.
        let vlc_passwords = std::mem::take(&mut self.vlc_passwords)
            .into_iter()
            .map(|(index, password)| (index, password.start()))
            .collect::<Vec<_>>();
        let server_keys = std::mem::take(&mut self.server_keys)
            .into_iter()
            .map(|(source, key)| (source, key.start()))
            .collect::<Vec<_>>();
        let stash_key = self
            .stash_key
            .take()
            .map(credentials::PasswordUpdate::start);
        let handy_keys = self
            .handy_keys
            .into_iter()
            .map(|(index, (key, revision))| (index, revision, key.start()))
            .collect::<Vec<_>>();
        let shortcut_keys = shortcuts::start_shortcut_key_writes(self.shortcut_keys);
        let mut credential_error = None;
        for (index, password) in vlc_passwords {
            match password.finish(runtime) {
                Ok(saved) => {
                    let settings = if index == 0 {
                        Some(&mut self.settings.vlc)
                    } else {
                        self.settings.source_instances.vlc.get_mut(&index)
                    };
                    if let Some(settings) = settings {
                        settings.saved_password = saved;
                    }
                }
                Err(error) => {
                    credential_error.get_or_insert(error);
                }
            }
        }
        for (source, key) in server_keys {
            match key.finish(runtime) {
                Ok(saved) => {
                    if let Some(settings) = self.settings.server_settings_mut(source) {
                        settings.saved_key = saved;
                    }
                }
                Err(error) => {
                    credential_error.get_or_insert(error);
                }
            }
        }
        for (index, revision, pending) in handy_keys {
            match pending.finish(runtime) {
                Ok(stored) => {
                    let settings = if index == 0 {
                        Some(&mut self.settings.handy)
                    } else {
                        self.settings.handy_instances.get_mut(&index)
                    };
                    if let Some(settings) = settings {
                        settings.saved_key = stored;
                        settings.key_revision = revision.filter(|_| stored);
                    }
                }
                Err(_) => {
                    credential_error.get_or_insert_with(|| {
                        "Could not save Handy credentials in the credential store".to_owned()
                    });
                }
            }
        }
        if let Some(error) = shortcuts::finish_shortcut_key_writes(
            shortcut_keys,
            &mut self.settings.shortcuts,
            runtime,
        ) {
            credential_error.get_or_insert(error);
        }
        if let Some(key) = stash_key {
            match key.finish(runtime) {
                Ok(stored) => self.settings.stash_repository.saved_key = stored,
                Err(error) => {
                    credential_error.get_or_insert(error);
                }
            }
        }
        Ok(FinishedDesktop {
            settings: self.settings,
            output_error,
            credential_error,
        })
    }
}
