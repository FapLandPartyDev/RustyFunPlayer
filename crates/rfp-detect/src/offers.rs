//! The apps and devices the detector finds besides games, each announced
//! over Funlink while it is found and withdrawn once it is gone.

use std::{collections::BTreeMap, time::Instant};

use rfp_adapters::sources::funlink::{self, ANNOUNCE_INTERVAL, Announcement, Announcer};

#[derive(Debug)]
struct Offered {
    announcement: Announcement,
    announced: Option<Instant>,
    rounds: u32,
    hub_seen: bool,
    notified: bool,
}

/// The announcements of everything found, by ID.
#[derive(Debug, Default)]
pub struct Offers {
    offers: BTreeMap<String, Offered>,
}

impl Offers {
    /// Announces what is found now: a new or changed record at once, others
    /// every announce interval. Says goodbye for what is no longer found.
    pub async fn sync(&mut self, found: Vec<Announcement>, announcer: &Announcer) {
        let gone: Vec<String> = self
            .offers
            .keys()
            .filter(|id| !found.iter().any(|announcement| &announcement.id == *id))
            .cloned()
            .collect();
        for id in gone {
            if let Some(offered) = self.offers.remove(&id) {
                eprintln!("{} is gone", offered.announcement.name);
                bye(announcer, &offered.announcement).await;
            }
        }
        for announcement in found {
            match self.offers.get_mut(&announcement.id) {
                Some(offered) if offered.announcement == announcement => {}
                Some(offered) => {
                    // Another launch is a new offer.
                    if offered.announcement.session != announcement.session {
                        bye(announcer, &offered.announcement).await;
                        offered.rounds = 0;
                        offered.hub_seen = false;
                        offered.notified = false;
                    }
                    offered.announcement = announcement;
                    offered.announced = None;
                }
                None => {
                    eprintln!("found {}", announcement.name);
                    self.offers.insert(
                        announcement.id.clone(),
                        Offered {
                            announcement,
                            announced: None,
                            rounds: 0,
                            hub_seen: false,
                            notified: false,
                        },
                    );
                }
            }
        }
        for offered in self.offers.values_mut() {
            if offered
                .announced
                .is_some_and(|at| at.elapsed() < ANNOUNCE_INTERVAL)
            {
                continue;
            }
            offered.announced = Some(Instant::now());
            offered.rounds += 1;
            for port in funlink::ports() {
                offered.hub_seen |= announcer
                    .announce(port, &offered.announcement)
                    .await
                    .is_some();
            }
        }
    }

    /// The offers no hub answered for `rounds` announcements, each once, to
    /// offer RustyFunPlayer itself.
    pub fn unanswered(&mut self, rounds: u32) -> Vec<Announcement> {
        self.offers
            .values_mut()
            .filter(|offered| !offered.hub_seen && !offered.notified && offered.rounds >= rounds)
            .map(|offered| {
                offered.notified = true;
                offered.announcement.clone()
            })
            .collect()
    }

    pub async fn withdraw(&mut self, announcer: &Announcer) {
        for offered in std::mem::take(&mut self.offers).into_values() {
            bye(announcer, &offered.announcement).await;
        }
    }
}

async fn bye(announcer: &Announcer, announcement: &Announcement) {
    for port in funlink::ports() {
        announcer.bye(port, announcement).await;
    }
}

/// A session per launch of a process, so a detector that restarts while it
/// runs keeps the session, and the answers given to it hold.
pub fn launch_session(prefix: &str, start: u64, pid: u32) -> String {
    format!("{prefix}{start:012x}{pid:08x}")
}

/// A display name for an announcement: without control characters and at
/// most 64 characters.
pub fn display_name(name: &str, fallback: &str) -> String {
    let name: String = name
        .chars()
        .filter(|character| !character.is_control())
        .take(64)
        .collect();
    if name.trim().is_empty() {
        fallback.into()
    } else {
        name
    }
}
