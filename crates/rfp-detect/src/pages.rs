//! Web pages that connect to the IVE bridge. A browser lets any page open a
//! WebSocket to it, and the bridge tells what video IVE plays. IVE's own
//! extension connects without asking; the first time another page connects,
//! a desktop notification asks, since the detector has no window. The
//! answers are the app's: read from and saved to the lists its inputs ask
//! with, so one answer covers both and the app lists it for removal.

use std::{
    collections::{HashMap, HashSet},
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
    process::{Command, Stdio},
    sync::{Arc, Mutex, MutexGuard},
};

use rfp_adapters::{
    inputs::web_pages::{ALLOWED_FILE, BLOCKED_FILE, PageGate},
    sources::funlink::{NeverAsk, NeverAskChanges},
};
use serde_json::Value;
use tokio::sync::watch;

/// The saved settings and the profile file the app writes.
type Profile = fn() -> (Value, Option<PathBuf>);
/// Asks about a page: allowed, blocked, or no answer.
type Ask = fn(&str) -> Option<bool>;

#[derive(Debug, Default)]
struct State {
    /// Pages whose notification closed without an answer, refused until the
    /// detector restarts, so a page cannot keep asking.
    declined: HashSet<String>,
    /// The answer each open notification will give, by origin.
    asking: HashMap<String, watch::Receiver<Option<bool>>>,
}

/// Lets in the pages the user allowed and asks about new ones.
#[derive(Debug)]
pub struct PageNotices {
    state: Arc<Mutex<State>>,
    profile: Profile,
    ask: Ask,
}

impl PageNotices {
    pub fn user() -> Self {
        Self::with(
            || {
                let (settings, file) = crate::profile();
                (settings, file.map(|file| file.path().to_owned()))
            },
            notify,
        )
    }

    fn with(profile: Profile, ask: Ask) -> Self {
        Self {
            state: Arc::default(),
            profile,
            ask,
        }
    }
}

impl PageGate for PageNotices {
    fn admit(&self, origin: &str) -> Pin<Box<dyn Future<Output = bool> + Send>> {
        let (settings, file) = (self.profile)();
        let lists = Lists::load(&settings, file.as_deref());
        if let Some(answer) = lists.answer(origin) {
            return Box::pin(async move { answer });
        }
        let mut state = lock(&self.state);
        if state.declined.contains(origin) {
            return Box::pin(async { false });
        }
        let mut answer = match state.asking.get(origin) {
            // One notification for every connection of a page.
            Some(asking) => asking.clone(),
            None => {
                let (sender, receiver) = watch::channel(None);
                state.asking.insert(origin.to_owned(), receiver.clone());
                let (shared, ask, origin) = (self.state.clone(), self.ask, origin.to_owned());
                std::thread::spawn(move || {
                    let answer = ask(&origin);
                    match answer {
                        Some(allowed) => lists.save(file.as_deref(), &origin, allowed),
                        None => {
                            lock(&shared).declined.insert(origin.clone());
                        }
                    }
                    lock(&shared).asking.remove(&origin);
                    let _ = sender.send(Some(answer == Some(true)));
                });
                receiver
            }
        };
        Box::pin(async move {
            answer
                .wait_for(Option::is_some)
                .await
                .is_ok_and(|answer| *answer == Some(true))
        })
    }
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The pages answered for good: the profile's `inputs.web_pages` lists with
/// the answers saved beside it applied.
#[derive(Debug, Default)]
struct Lists {
    supplied_allowed: Vec<NeverAsk>,
    supplied_blocked: Vec<NeverAsk>,
    allowed: Vec<NeverAsk>,
    blocked: Vec<NeverAsk>,
}

impl Lists {
    fn load(settings: &Value, file: Option<&Path>) -> Self {
        let supplied = |key: &str| -> Vec<NeverAsk> {
            serde_json::from_value(settings["inputs"]["web_pages"][key].clone()).unwrap_or_default()
        };
        let applied = |supplied: &[NeverAsk], name: &str| match file {
            Some(file) => NeverAskChanges::load(&file.with_file_name(name)).apply(supplied),
            None => supplied.to_vec(),
        };
        let (supplied_allowed, supplied_blocked) = (supplied("allowed"), supplied("blocked"));
        Self {
            allowed: applied(&supplied_allowed, ALLOWED_FILE),
            blocked: applied(&supplied_blocked, BLOCKED_FILE),
            supplied_allowed,
            supplied_blocked,
        }
    }

    fn answer(&self, origin: &str) -> Option<bool> {
        let listed = |list: &[NeverAsk]| list.iter().any(|page| page.id == origin);
        if listed(&self.allowed) {
            Some(true)
        } else if listed(&self.blocked) {
            Some(false)
        } else {
            None
        }
    }

    /// Saves an answer beside the profile, as the app does.
    fn save(&self, file: Option<&Path>, origin: &str, allowed: bool) {
        let Some(file) = file else {
            return;
        };
        let page = NeverAsk {
            id: origin.to_owned(),
            name: site(origin).to_owned(),
            address: None,
        };
        let (add, add_supplied, remove, remove_supplied) = if allowed {
            (
                ALLOWED_FILE,
                &self.supplied_allowed,
                BLOCKED_FILE,
                &self.supplied_blocked,
            )
        } else {
            (
                BLOCKED_FILE,
                &self.supplied_blocked,
                ALLOWED_FILE,
                &self.supplied_allowed,
            )
        };
        let saved = NeverAskChanges::update(&file.with_file_name(remove), |changes| {
            changes.remove(origin, remove_supplied);
        })
        .and_then(|_| {
            NeverAskChanges::update(&file.with_file_name(add), |changes| {
                changes.add(page, add_supplied);
            })
        });
        if let Err(error) = saved {
            eprintln!("cannot save the answer for {origin}: {error}");
        }
    }
}

/// The page's address without its scheme.
fn site(origin: &str) -> &str {
    origin.split_once("://").map_or(origin, |(_, site)| site)
}

/// Asks with a desktop notification and waits for its answer.
#[cfg(not(target_os = "macos"))]
fn notify(origin: &str) -> Option<bool> {
    let output = Command::new("notify-send")
        .args([
            "--app-name=RustyFunPlayer",
            "--icon=io.github.faplandpartydev.RustyFunPlayer",
            "--hint=string:desktop-entry:io.github.faplandpartydev.RustyFunPlayer",
            "--urgency=critical",
            "--action=allow=Allow",
            "--action=block=Block this site",
            "--wait",
            &format!("{} wants to use the IVE bridge", site(origin)),
            "It could see which videos IVE plays. Allow it only if you trust it.",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let Ok(output) = output else {
        eprintln!("cannot ask about {origin}, so it is refused: notify-send is missing");
        return None;
    };
    match String::from_utf8_lossy(&output.stdout).trim() {
        "allow" => Some(true),
        "block" => Some(false),
        _ => None,
    }
}

/// Asks in a dialog and waits for its answer; macOS notifications from a
/// script have no buttons.
#[cfg(target_os = "macos")]
fn notify(origin: &str) -> Option<bool> {
    const ALLOW: &str = "Allow";
    const BLOCK: &str = "Block this site";
    const LATER: &str = "Not now";
    let answer = dialog(
        &format!("{} wants to use the IVE bridge", site(origin)),
        "It could see which videos IVE plays. Allow it only if you trust it.",
        &[BLOCK, LATER, ALLOW],
        LATER,
        LATER,
    );
    match answer.as_deref() {
        Some(ALLOW) => Some(true),
        Some(BLOCK) => Some(false),
        _ => None,
    }
}

/// How long a dialog waits for an answer.
#[cfg(target_os = "macos")]
const DIALOG_TIMEOUT: &str = "120";

/// Shows a dialog with `buttons` and returns the one clicked; `None` when it
/// was cancelled with `cancel`, went unanswered or could not be shown. The
/// texts reach AppleScript as arguments, so a page's name cannot run as
/// script.
#[cfg(target_os = "macos")]
pub fn dialog(
    title: &str,
    message: &str,
    buttons: &[&str],
    cancel: &str,
    default: &str,
) -> Option<String> {
    const SCRIPT: [&str; 5] = [
        "on run argv",
        "set answer to display dialog (item 2 of argv) with title (item 1 of argv) \
         buttons (items 6 thru -1 of argv) default button (item 4 of argv) \
         cancel button (item 3 of argv) giving up after ((item 5 of argv) as integer) \
         with icon note",
        "if gave up of answer then return \"\"",
        "return button returned of answer",
        "end run",
    ];
    let output = Command::new("/usr/bin/osascript")
        .args(SCRIPT.iter().flat_map(|line| ["-e", line]))
        .args([title, message, cancel, default, DIALOG_TIMEOUT])
        .args(buttons)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let output = match output {
        Ok(output) => output,
        Err(error) => {
            eprintln!("cannot ask with a dialog: {error}");
            return None;
        }
    };
    let answer = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (output.status.success() && !answer.is_empty()).then_some(answer)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    static ASKED: AtomicUsize = AtomicUsize::new(0);
    static FOLDER: std::sync::OnceLock<Option<tempfile::TempDir>> = std::sync::OnceLock::new();

    fn profile() -> (Value, Option<PathBuf>) {
        let folder = FOLDER.get_or_init(|| tempfile::tempdir().ok());
        let settings = serde_json::json!({ "inputs": { "web_pages": {
            "blocked": [{ "id": "https://supplied.example", "name": "supplied.example" }],
        } } });
        // Without a folder nothing is kept, and the test fails.
        let file = folder
            .as_ref()
            .map(|folder| folder.path().join("settings.json"));
        (settings, file)
    }

    fn ask(origin: &str) -> Option<bool> {
        ASKED.fetch_add(1, Ordering::SeqCst);
        // Slow enough that the second connection finds the question open.
        std::thread::sleep(std::time::Duration::from_millis(100));
        match origin {
            "https://allowed.example" => Some(true),
            "https://blocked.example" => Some(false),
            _ => None,
        }
    }

    #[tokio::test]
    async fn pages_are_asked_about_once_and_answers_are_kept_as_the_app_keeps_them() {
        let pages = PageNotices::with(profile, ask);
        // Two connections of a page share one question.
        let (first, second) = tokio::join!(
            pages.admit("https://allowed.example"),
            pages.admit("https://allowed.example")
        );
        assert!(first && second);
        assert!(!pages.admit("https://blocked.example").await);
        assert!(!pages.admit("https://ignored.example").await);
        assert_eq!(ASKED.load(Ordering::SeqCst), 3);

        // Later connections, and a new detector, use the answers.
        let later = PageNotices::with(profile, ask);
        assert!(later.admit("https://allowed.example").await);
        assert!(!later.admit("https://blocked.example").await);
        assert!(!pages.admit("https://ignored.example").await);
        assert!(!pages.admit("https://supplied.example").await);
        assert_eq!(ASKED.load(Ordering::SeqCst), 3);

        // Saved where the app reads its own answers.
        let (settings, file) = profile();
        let lists = Lists::load(&settings, file.as_deref());
        let ids = |list: &[NeverAsk]| list.iter().map(|page| page.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&lists.allowed), ["https://allowed.example"]);
        assert_eq!(
            ids(&lists.blocked),
            ["https://supplied.example", "https://blocked.example"]
        );
        assert_eq!(lists.allowed[0].name, "allowed.example");
    }
}
