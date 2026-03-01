//! Plex 1.34-era account selection and session monitoring.

use std::{sync::atomic::Ordering, time::Duration};

use hyper::{Method, StatusCode};
use serde::Deserialize;

use super::{DeviceInfo, Item, ServerApi, ServerControl, ServerError, Session, State};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct PlexRoute {
    pub(super) machine: String,
    pub(super) stream: &'static str,
    pub(super) timeline: bool,
}

#[derive(Deserialize)]
struct Response<T> {
    #[serde(rename = "MediaContainer")]
    container: T,
}

#[derive(Deserialize)]
struct Accounts {
    #[serde(default, rename = "Account")]
    accounts: Vec<Account>,
}

#[derive(Deserialize)]
struct Account {
    #[serde(default, deserialize_with = "account_id")]
    id: Option<u64>,
    name: Option<String>,
}

fn account_id<'de, D: serde::Deserializer<'de>>(decoder: D) -> Result<Option<u64>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum WireId {
        Numeric(u64),
        Text(String),
        Other(serde::de::IgnoredAny),
    }
    Ok(match WireId::deserialize(decoder)? {
        WireId::Numeric(number) => Some(number),
        WireId::Text(text) => text.parse().ok(),
        WireId::Other(_) => None,
    })
}

#[derive(Deserialize)]
struct Clients {
    #[serde(default, rename = "Server")]
    clients: Vec<ClientInfo>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClientInfo {
    machine_identifier: String,
    protocol_capabilities: Option<String>,
}

impl ClientInfo {
    fn supports(&self, capability: &str) -> bool {
        self.protocol_capabilities
            .as_deref()
            .is_some_and(|capabilities| {
                capabilities
                    .split(',')
                    .any(|item| item.trim().eq_ignore_ascii_case(capability))
            })
    }
}

#[derive(Deserialize)]
struct Sessions {
    #[serde(default, rename = "Metadata")]
    items: Vec<Playback>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Playback {
    session_key: Option<String>,
    rating_key: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    view_offset: Option<i64>,
    duration: Option<i64>,
    #[serde(rename = "User")]
    user: Option<Account>,
    #[serde(rename = "Player")]
    player: Option<Player>,
    #[serde(rename = "Session")]
    session: Option<SessionInfo>,
    #[serde(default, rename = "Media")]
    media: Vec<Media>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Player {
    #[serde(default, rename = "userID", deserialize_with = "account_id")]
    user_id: Option<u64>,
    machine_identifier: Option<String>,
    state: Option<String>,
}

#[derive(Deserialize)]
struct SessionInfo {
    id: String,
}

#[derive(Deserialize)]
struct Media {
    selected: Option<bool>,
    duration: Option<i64>,
    #[serde(default, rename = "Part")]
    parts: Vec<Part>,
}

#[derive(Deserialize)]
struct Part {
    file: Option<String>,
    duration: Option<i64>,
    selected: Option<bool>,
}

impl ServerApi {
    pub(super) async fn plex_accounts(
        &self,
        deadline: Duration,
    ) -> Result<Vec<DeviceInfo>, ServerError> {
        let response: Response<Accounts> = self.get(&["accounts"], &[], deadline).await?;
        Ok(response
            .container
            .accounts
            .into_iter()
            .filter_map(|account| {
                let id = account.id?;
                let name = account.name?;
                let name = name.trim();
                if name.is_empty() || id == 0 {
                    return None;
                }
                Some(DeviceInfo {
                    id: Some(id.to_string()),
                    name: Some(name.to_owned()),
                    reported_device_id: None,
                    custom_name: None,
                    app_name: None,
                    app_version: None,
                    last_user_id: None,
                })
            })
            .collect())
    }

    pub(super) async fn plex_active_session(
        &self,
        account: &str,
        deadline: Duration,
    ) -> Result<Option<Session>, ServerError> {
        let account_id = account
            .parse::<u64>()
            .map_err(|_| ServerError::UnknownDevice)?;
        let sessions = self.get::<Response<Sessions>>(&["status", "sessions"], &[], deadline);
        let clients =
            self.get::<Response<Clients>>(&["clients"], &[], deadline.min(super::POLL_INTERVAL));
        let (sessions, clients) = tokio::join!(sessions, clients);
        let clients = clients
            .map(|response| response.container.clients)
            .unwrap_or_default();
        Ok(sessions?
            .container
            .items
            .into_iter()
            .filter(|item| {
                item.user
                    .as_ref()
                    .and_then(|user| user.id)
                    .or_else(|| item.player.as_ref().and_then(|player| player.user_id))
                    == Some(account_id)
            })
            .filter_map(|item| item.observation(account, &clients))
            .max_by(|left, right| {
                let rank = |session: &Session| {
                    (
                        session.position().is_some(),
                        session
                            .play_state
                            .as_ref()
                            .is_some_and(|state| !state.is_paused),
                    )
                };
                rank(left)
                    .cmp(&rank(right))
                    .then_with(|| left.id.cmp(&right.id))
            }))
    }

    pub(super) async fn plex_control(
        &self,
        route: &PlexRoute,
        control: ServerControl,
    ) -> Result<(), ServerError> {
        // Legacy Companion clients register a controller when it polls the
        // timeline. Other players may support commands without a timeline.
        if route.timeline {
            let sequence = self.plex_sequence();
            let registration = self
                .request(
                    Method::GET,
                    &["player", "timeline", "poll"],
                    &[("wait", "0"), ("commandID", &sequence)],
                    super::POLL_INTERVAL,
                    Some(&route.machine),
                )
                .await;
            match registration {
                Ok(_)
                | Err(ServerError::Http(
                    StatusCode::NOT_FOUND
                    | StatusCode::METHOD_NOT_ALLOWED
                    | StatusCode::NOT_IMPLEMENTED,
                )) => {}
                Err(error) => return Err(error),
            }
        }

        let sequence = self.plex_sequence();
        let mut query: Vec<(&str, &str)> = vec![("type", route.stream), ("commandID", &sequence)];
        let position;
        let action = match control {
            ServerControl::Play(true) => "play",
            ServerControl::Play(false) => "pause",
            ServerControl::Seek(time) => {
                position = (time.ticks() / 10_000).to_string();
                query.push(("offset", &position));
                "seekTo"
            }
        };
        self.request(
            Method::GET,
            &["player", "playback", action],
            &query,
            Duration::from_secs(1),
            Some(&route.machine),
        )
        .await?;
        Ok(())
    }

    fn plex_sequence(&self) -> String {
        self.command
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1)
            .to_string()
    }
}

impl Playback {
    fn observation(self, account: &str, clients: &[ClientInfo]) -> Option<Session> {
        let stream = match self.kind.as_deref()? {
            "movie" | "episode" | "clip" => "video",
            "track" => "music",
            _ => return None,
        };
        let player = self.player?;
        let paused = match player.state.as_deref()? {
            "playing" => false,
            "paused" | "buffering" => true,
            _ => return None,
        };
        let media = self
            .media
            .iter()
            .find(|media| media.selected == Some(true))
            .or_else(|| self.media.first())?;
        let part = media
            .parts
            .iter()
            .find(|part| part.selected == Some(true))
            .or_else(|| media.parts.first())?;
        let path = part
            .file
            .as_ref()
            .filter(|path| !path.trim().is_empty())?
            .clone();
        let session = self
            .session
            .and_then(|session| (!session.id.trim().is_empty()).then_some(session.id))
            .or(self.session_key)
            .filter(|key| !key.is_empty())?;
        let mut remote = false;
        let route = player
            .machine_identifier
            .filter(|machine| !machine.is_empty())
            .map(|machine| {
                let client = clients.iter().find(|client| {
                    client.machine_identifier == machine && client.supports("playback")
                });
                remote = client.is_some();
                PlexRoute {
                    machine,
                    stream,
                    timeline: client.is_some_and(|client| client.supports("timeline")),
                }
            });
        Some(Session {
            id: session,
            device_id: Some(account.to_owned()),
            supports_remote_control: Some(remote),
            now_playing_item: Some(Item {
                id: self.rating_key,
                path: Some(path),
                run_time_ticks: self
                    .duration
                    .or(media.duration)
                    .or(part.duration)
                    .and_then(milliseconds_to_ticks),
            }),
            play_state: Some(State {
                position_ticks: self.view_offset.and_then(milliseconds_to_ticks),
                is_paused: paused,
                playback_rate: Some(1.0),
                can_seek: Some(remote),
            }),
            plex_route: route,
        })
    }
}

fn milliseconds_to_ticks(value: i64) -> Option<i64> {
    value.checked_mul(10_000)
}
