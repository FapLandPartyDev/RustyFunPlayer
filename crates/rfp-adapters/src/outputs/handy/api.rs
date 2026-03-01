use std::{fmt, io, time::Duration};

use http_body_util::Full;
use hyper::{Method, Request, StatusCode, body::Bytes, header};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use url::Url;

use super::stream::{Append, StreamState};
use crate::http::{HttpClient, HttpError};

const ROOT: &str = "https://www.handyfeeling.com/api/handy-rest/v3";
const HOSTING: &str = "https://www.handyfeeling.com/api/hosting/v2/upload";
const MAX_SCRIPT: usize = 8 * 1024 * 1024;
const MAX_BODY: usize = 65_536;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(2);
const DEVICE_TIMEOUT_MS: u32 = 5000;
const DEVICE_REQUEST_TIMEOUT: Duration = Duration::from_millis(7500);
const CONNECTION_KEY: &str = "x-connection-key";
const APPLICATION_ID: &str = "x-api-key";
/// The application ID used when none is entered, set at build time. Handy
/// application IDs are non-privileged: every device call also needs the
/// user's connection key.
const BUILTIN_APPLICATION_ID: &str = match option_env!("RFP_HANDY_APPLICATION_ID") {
    Some(id) => id,
    None => "",
};

#[derive(Debug, thiserror::Error)]
pub enum HandyError {
    #[error("Enter a valid Handy application ID and connection key")]
    Credentials,
    #[error("Could not read HTTPS certificates: {0}")]
    Certificates(#[source] io::Error),
    #[error("The Handy API could not be reached")]
    Transport(#[from] hyper_util::client::legacy::Error),
    #[error("The Handy API did not respond in time")]
    Timeout,
    #[error(
        "The Handy command outcome is unknown because the server connection ended without a device response"
    )]
    Unconfirmed,
    #[error("HSSP cannot apply the active axis smart limit. Choose HSP or HDSP.")]
    UnsupportedMotionPolicy,
    #[error("The Handy API returned HTTP {0}")]
    Http(StatusCode),
    #[error("The Handy API rejected the command (code {0})")]
    Device(i64),
    #[error("The Handy API returned an invalid response")]
    Response,
    #[error("The Handy is disconnected")]
    Offline,
    #[error("This output requires Handy firmware 4 or newer")]
    Firmware,
    #[error(
        "A critical firmware update is required. Open https://links.handyfeeling.com/firmware-update"
    )]
    UpdateRequired,
    #[error("Invalid Handy HDSP position or duration")]
    Movement,
    #[error("The script does not fit the Handy upload format")]
    ScriptFormat,
    #[error("The Handy playback buffer missed its transmission deadline")]
    BufferExpired,
    #[error("The playback owner stopped")]
    Playback,
    #[error("The Handy output worker stopped unexpectedly")]
    Worker(#[from] tokio::task::JoinError),
    #[error("{run}. Stopping the Handy also failed: {cleanup}")]
    Cleanup {
        run: Box<HandyError>,
        cleanup: Box<HandyError>,
    },
}

impl From<HttpError> for HandyError {
    fn from(error: HttpError) -> Self {
        match error {
            HttpError::Transport(error) => Self::Transport(error),
            HttpError::Status(status) => Self::Http(status),
            HttpError::Timeout => Self::Timeout,
            HttpError::Body(_) => Self::Response,
        }
    }
}

/// A complete body that is not valid JSON for the requested type.
impl From<serde_json::Error> for HandyError {
    fn from(_: serde_json::Error) -> Self {
        Self::Response
    }
}

struct Credentials {
    application_id: header::HeaderValue,
    connection_key: header::HeaderValue,
}

pub struct Api {
    root: String,
    hosting: String,
    credentials: Credentials,
    client: HttpClient<Full<Bytes>>,
}

impl fmt::Debug for Api {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("HandyApi").finish_non_exhaustive()
    }
}

impl Api {
    /// Whether this build carries an application ID to use when none is entered.
    pub const fn has_builtin_application() -> bool {
        !BUILTIN_APPLICATION_ID.is_empty()
    }

    /// Connects with the entered application ID, or the built-in one when it is blank.
    pub fn new(application_id: &str, connection_key: &str) -> Result<Self, HandyError> {
        Self::with_root(ROOT, application_id, connection_key)
    }

    pub(super) fn with_root(
        root: &str,
        application_id: &str,
        connection_key: &str,
    ) -> Result<Self, HandyError> {
        fn credential(input: &str) -> Result<header::HeaderValue, HandyError> {
            let input = input.trim();
            if input.is_empty() || !input.bytes().all(|byte| byte.is_ascii_graphic()) {
                return Err(HandyError::Credentials);
            }
            let mut value =
                header::HeaderValue::from_str(input).map_err(|_| HandyError::Credentials)?;
            value.set_sensitive(true);
            Ok(value)
        }

        let application_id = if application_id.trim().is_empty() {
            BUILTIN_APPLICATION_ID
        } else {
            application_id
        };
        let credentials = Credentials {
            application_id: credential(application_id)?,
            connection_key: credential(connection_key)?,
        };
        Ok(Self {
            root: root.into(),
            hosting: HOSTING.into(),
            credentials,
            client: HttpClient::https().map_err(HandyError::Certificates)?,
        })
    }

    #[cfg(test)]
    pub(super) fn set_hosting(&mut self, url: &str) {
        self.hosting = url.into();
    }

    pub async fn check_device(&self) -> Result<(), HandyError> {
        #[derive(Deserialize)]
        struct Connected {
            connected: bool,
        }

        #[derive(Deserialize)]
        struct Firmware {
            fw_version: String,
            fw_status: u8,
        }

        if !self.device_get::<Connected>("connected").await?.connected {
            return Err(HandyError::Offline);
        }
        let firmware = self.device_get::<Firmware>("info").await?;
        match firmware.fw_status {
            0 | 1 => {}
            2 => return Err(HandyError::UpdateRequired),
            _ => return Err(HandyError::Response),
        }
        let major = firmware
            .fw_version
            .split('.')
            .next()
            .and_then(|part| part.parse::<u32>().ok());
        if !major.is_some_and(|major| major >= 4) {
            return Err(HandyError::Firmware);
        }
        Ok(())
    }

    pub async fn enter_hdsp(&self) -> Result<(), HandyError> {
        self.set_mode(2).await
    }

    pub async fn idle(&self) -> Result<(), HandyError> {
        self.set_mode(7).await
    }

    async fn set_mode(&self, mode: u8) -> Result<(), HandyError> {
        #[derive(Serialize, Deserialize)]
        struct Mode {
            mode: u8,
        }

        let active: Mode = self.device_put("mode2", &Mode { mode }).await?;
        if mode != active.mode {
            return Err(HandyError::Response);
        }
        Ok(())
    }

    pub async fn hdsp_move(&self, position: f64, duration_ms: u32) -> Result<(), HandyError> {
        #[derive(Serialize)]
        struct Xpt {
            xp: f64,
            t: u32,
            stop_on_target: bool,
            immediate_rsp: bool,
        }

        if !(0.0..=1.0).contains(&position) || duration_ms == 0 {
            return Err(HandyError::Movement);
        }
        // The API recommends continuing through the target so that successive
        // moves join smoothly. An immediate reply skips waiting for the
        // device's acknowledgement, which would delay the next move by a
        // second trip through the server.
        let command = Xpt {
            xp: position,
            t: duration_ms,
            stop_on_target: false,
            immediate_rsp: true,
        };
        self.device_put::<serde_json::Value>("hdsp/xpt", &command)
            .await
            .map(|_| ())
    }

    pub async fn server_time(&self) -> Result<u64, HandyError> {
        #[derive(Deserialize)]
        struct ServerTime {
            server_time: u64,
        }

        let response: ServerTime = self
            .send(Method::GET, "servertime", Bytes::new(), false)
            .await?;
        Ok(response.server_time)
    }

    pub async fn slider_position(&self) -> Result<f64, HandyError> {
        #[derive(Deserialize)]
        struct Slider {
            position: f64,
        }

        let Slider { position } = self.device_get("slider/state").await?;
        if !(0.0..=1.0).contains(&position) {
            return Err(HandyError::Response);
        }
        Ok(position)
    }

    pub async fn hsp_setup(&self) -> Result<StreamState, HandyError> {
        let state: StreamState = self.device_put("hsp/setup", &serde_json::json!({})).await?;
        state.validate()?;
        Ok(state)
    }

    pub async fn hsp_append(&self, points: &Append<'_>) -> Result<StreamState, HandyError> {
        self.device_put("hsp/add", points).await
    }

    pub async fn hsp_start(&self, server_time: u64) -> Result<StreamState, HandyError> {
        self.device_put(
            "hsp/play",
            &serde_json::json!({
                "start_time": 0,
                "server_time": server_time,
                "loop": false,
                "pause_on_starving": true
            }),
        )
        .await
    }

    pub async fn hsp_start_anchored(&self, points: &Append<'_>) -> Result<StreamState, HandyError> {
        #[derive(Serialize)]
        struct Replace<'a> {
            flush: bool,
            #[serde(flatten)]
            append: &'a Append<'a>,
        }
        #[derive(Serialize)]
        struct Start<'a> {
            start_time: u8,
            #[serde(rename = "loop")]
            looping: bool,
            pause_on_starving: bool,
            add: Replace<'a>,
        }
        self.device_put(
            "hsp/play",
            &Start {
                start_time: 0,
                looping: false,
                pause_on_starving: true,
                add: Replace {
                    flush: true,
                    append: points,
                },
            },
        )
        .await
    }

    pub async fn hsp_state(&self) -> Result<StreamState, HandyError> {
        let state: StreamState = self.device_get("hsp/state").await?;
        state.validate()?;
        Ok(state)
    }

    pub async fn upload_script(&self, script: &[u8]) -> Result<Url, HandyError> {
        #[derive(Deserialize)]
        struct HostedScript {
            url: String,
        }

        const BOUNDARY: &str = "rustyfunplayer-handy-script-boundary";
        if script.is_empty()
            || script.len() > MAX_SCRIPT
            || script
                .windows(BOUNDARY.len())
                .any(|part| part == BOUNDARY.as_bytes())
        {
            return Err(HandyError::ScriptFormat);
        }
        let head = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"script.funscript\"\r\nContent-Type: application/json\r\n\r\n",
        );
        let tail = format!("\r\n--{BOUNDARY}--\r\n");
        let mut body = Vec::with_capacity(head.len() + script.len() + tail.len());
        body.extend_from_slice(head.as_bytes());
        body.extend_from_slice(script);
        body.extend_from_slice(tail.as_bytes());
        let request = Request::post(self.hosting.as_str())
            .header(header::ACCEPT, "application/json")
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Full::new(Bytes::from(body)))
            .map_err(|_| HandyError::Response)?;
        let HostedScript { url } = self.send_json(request, Duration::from_secs(15)).await?;
        let url = Url::parse(&url).map_err(|_| HandyError::Response)?;
        if url.scheme() != "https"
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(HandyError::Response);
        }
        Ok(url)
    }

    pub async fn hssp_setup(&self, url: &Url) -> Result<(), HandyError> {
        self.device_command("hssp/setup", &serde_json::json!({"url": url.as_str()}))
            .await
    }

    pub async fn hssp_play(
        &self,
        start_time: u64,
        server_time: u64,
        rate: f64,
    ) -> Result<(), HandyError> {
        if !rate.is_finite() || rate <= 0.0 {
            return Err(HandyError::Movement);
        }
        self.device_command(
            "hssp/play",
            &serde_json::json!({
                "start_time": start_time, "server_time": server_time,
                "playback_rate": rate, "loop": false
            }),
        )
        .await
    }

    pub async fn hssp_pause(&self) -> Result<(), HandyError> {
        self.device_command("hssp/pause", &serde_json::json!({}))
            .await
    }

    pub async fn hssp_sync(
        &self,
        current_time: u64,
        server_time: u64,
        filter: f64,
    ) -> Result<(), HandyError> {
        self.device_command(
            "hssp/synctime",
            &serde_json::json!({
                "current_time": current_time, "server_time": server_time, "filter": filter
            }),
        )
        .await
    }

    pub async fn hssp_stop(&self) -> Result<(), HandyError> {
        self.device_command("hssp/stop", &serde_json::json!({}))
            .await
    }

    pub async fn hsp_sync(
        &self,
        current_time: u64,
        server_time: u64,
        filter: f64,
    ) -> Result<(), HandyError> {
        self.device_command(
            "hsp/synctime",
            &serde_json::json!({
                "current_time": current_time, "server_time": server_time, "filter": filter
            }),
        )
        .await
    }

    pub async fn hsp_stop(&self) -> Result<(), HandyError> {
        self.device_command("hsp/stop", &serde_json::json!({}))
            .await
    }

    async fn device_command(&self, path: &str, body: &impl Serialize) -> Result<(), HandyError> {
        self.device_put::<serde_json::Value>(path, body)
            .await
            .map(|_| ())
    }

    async fn device_get<T: DeserializeOwned>(&self, path: &str) -> Result<T, HandyError> {
        self.send::<Envelope<T>>(Method::GET, path, Bytes::new(), true)
            .await?
            .result()
    }

    async fn device_put<T: DeserializeOwned>(
        &self,
        path: &str,
        body: &impl Serialize,
    ) -> Result<T, HandyError> {
        let body = serde_json::to_vec(body).map_err(|_| HandyError::Response)?;
        let result = self
            .send::<Envelope<T>>(Method::PUT, path, Bytes::from(body), true)
            .await;
        match result {
            Err(HandyError::Timeout | HandyError::Transport(_)) => Err(HandyError::Unconfirmed),
            result => result?.result(),
        }
    }

    async fn send<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Bytes,
        authenticated: bool,
    ) -> Result<T, HandyError> {
        let mut uri = format!("{}/{path}", self.root);
        let deadline = if method == Method::PUT {
            use std::fmt::Write;
            write!(&mut uri, "?timeout={DEVICE_TIMEOUT_MS}").map_err(|_| HandyError::Response)?;
            DEVICE_REQUEST_TIMEOUT
        } else {
            REQUEST_TIMEOUT
        };
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::ACCEPT, "application/json");
        if authenticated {
            request = request
                .header(APPLICATION_ID, self.credentials.application_id.clone())
                .header(CONNECTION_KEY, self.credentials.connection_key.clone());
        }
        if !body.is_empty() {
            request = request.header(header::CONTENT_TYPE, "application/json");
        }
        let request = request
            .body(Full::new(body))
            .map_err(|_| HandyError::Response)?;
        self.send_json(request, deadline).await
    }

    async fn send_json<T: DeserializeOwned>(
        &self,
        request: Request<Full<Bytes>>,
        deadline: Duration,
    ) -> Result<T, HandyError> {
        self.client.send_json(request, MAX_BODY, deadline).await
    }
}

#[derive(Deserialize)]
struct DeviceError {
    code: i64,
}

#[derive(Deserialize)]
struct Envelope<T> {
    error: Option<DeviceError>,
    result: Option<T>,
}

impl<T> Envelope<T> {
    fn result(self) -> Result<T, HandyError> {
        match self.error {
            Some(error) => Err(HandyError::Device(error.code)),
            None => self.result.ok_or(HandyError::Response),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use tokio::net::TcpListener;

    use super::*;
    use crate::test_support::HttpRequest;

    struct Exchange {
        method_path: &'static str,
        request: Option<Value>,
        response: Value,
    }

    async fn peer(
        exchanges: Vec<Exchange>,
    ) -> Result<(Api, tokio::task::JoinHandle<io::Result<()>>), Box<dyn std::error::Error>> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let address = listener.local_addr()?;
        let api = Api::with_root(&format!("http://{address}"), "app-id", "connection-key")?;
        let task = tokio::spawn(async move {
            for exchange in exchanges {
                let mut stream = HttpRequest::accept(&listener).await?;
                let headers = &stream.head;
                assert_eq!(
                    headers.lines().next(),
                    Some(format!("{} HTTP/1.1", exchange.method_path).as_str()),
                );
                let clock = exchange.method_path == "GET /servertime";
                assert_eq!(headers.contains("x-api-key: app-id\r\n"), !clock);
                assert_eq!(
                    headers.contains("x-connection-key: connection-key\r\n"),
                    !clock
                );
                assert!(headers.contains("accept: application/json\r\n"));
                if let Some(request) = exchange.request {
                    assert!(headers.contains("content-type: application/json\r\n"));
                    assert_eq!(stream.json_body().await?, request);
                }
                stream
                    .reply("200 OK", &exchange.response.to_string())
                    .await?;
            }
            Ok(())
        });
        Ok((api, task))
    }

    #[test]
    fn blank_application_id_falls_back_to_the_builtin_one() {
        assert_eq!(
            Api::with_root("http://localhost", " ", "connection-key").is_ok(),
            Api::has_builtin_application()
        );
        assert!(Api::with_root("http://localhost", "", " ").is_err());
    }

    #[tokio::test]
    async fn confirmed_hdsp_move_and_idle_use_v3_envelopes()
    -> Result<(), Box<dyn std::error::Error>> {
        let (api, task) = peer(vec![
            Exchange {
                method_path: "GET /connected",
                request: None,
                response: json!({"result": {"connected": true}}),
            },
            Exchange {
                method_path: "GET /info",
                request: None,
                response: json!({"result": {"fw_version": "4.2.0", "fw_status": 1}}),
            },
            Exchange {
                method_path: "PUT /mode2?timeout=5000",
                request: Some(json!({"mode": 2})),
                response: json!({"result": {"mode": 2, "mode_session_id": 2}}),
            },
            Exchange {
                method_path: "PUT /hdsp/xpt?timeout=5000",
                request: Some(
                    json!({"xp": 0.625, "t": 725, "immediate_rsp": true, "stop_on_target": false}),
                ),
                response: json!({"result": "ok"}),
            },
            Exchange {
                method_path: "PUT /mode2?timeout=5000",
                request: Some(json!({"mode": 7})),
                response: json!({"result": {"mode": 7}}),
            },
            Exchange {
                method_path: "GET /servertime",
                request: None,
                response: json!({"server_time": 1707836664395_u64}),
            },
        ])
        .await?;
        api.check_device().await?;
        api.enter_hdsp().await?;
        assert!(matches!(
            api.hdsp_move(f64::NAN, 100).await,
            Err(HandyError::Movement)
        ));
        assert!(matches!(
            api.hdsp_move(0.5, 0).await,
            Err(HandyError::Movement)
        ));
        api.hdsp_move(0.625, 725).await?;
        api.idle().await?;
        assert_eq!(api.server_time().await?, 1_707_836_664_395);
        task.await??;
        Ok(())
    }

    #[tokio::test]
    async fn critical_firmware_and_device_error_take_precedence_over_success()
    -> Result<(), Box<dyn std::error::Error>> {
        let (api, task) = peer(vec![
            Exchange {
                method_path: "GET /connected",
                request: None,
                response: json!({"result": {"connected": true}}),
            },
            Exchange {
                method_path: "GET /info",
                request: None,
                response: json!({"result": {"fw_version": "4.2.0", "fw_status": 2}}),
            },
            Exchange {
                method_path: "PUT /mode2?timeout=5000",
                request: Some(json!({"mode": 2})),
                response: json!({"result": {"mode": 2}, "error": {"code": 1002}}),
            },
        ])
        .await?;
        assert!(matches!(
            api.check_device().await,
            Err(HandyError::UpdateRequired)
        ));
        assert!(matches!(
            api.enter_hdsp().await,
            Err(HandyError::Device(1002))
        ));
        task.await??;
        Ok(())
    }
}
