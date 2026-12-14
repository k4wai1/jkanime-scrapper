use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Default)]
pub struct AnimeSummary {
    pub title: String,
    pub slug: String,
    pub url: String,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub anime_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episodes: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub synopsis: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub studios: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anime_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base64_id: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SearchResults {
    pub query: String,
    pub page: u32,
    pub count: usize,
    pub items: Vec<AnimeSummary>,
}

#[derive(Debug, Serialize)]
pub struct YearResults {
    pub year: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    pub page: u32,
    pub last_page: u32,
    pub total: u32,
    pub items: Vec<AnimeSummary>,
}

#[derive(Debug, Serialize, Default)]
pub struct ScheduleEntry {
    pub title: String,
    pub slug: String,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_episode: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated: Option<String>,
}

#[derive(Debug, Serialize, Default)]
pub struct ScheduleDay {
    pub day: String,
    pub items: Vec<ScheduleEntry>,
}

#[derive(Debug, Serialize)]
pub struct Schedule {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season: Option<String>,
    pub days: Vec<ScheduleDay>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct AltTitle {
    pub label: String,
    pub values: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct RelatedTitle {
    pub title: String,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct EpisodeRef {
    pub number: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
}

#[derive(Debug, Serialize, Default)]
pub struct AnimeInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    pub title: String,
    pub slug: String,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub synopsis: Option<String>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub anime_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub genres: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub studios: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub demographics: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub languages: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aired: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub alternative_titles: Vec<AltTitle>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub related_titles: Vec<RelatedTitle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trailer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub votes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episodes_total: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode_pages: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_episode: Option<EpisodeRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_episode: Option<EpisodeRef>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EpisodeEntry {
    pub id: u64,
    pub number: u32,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub timestamp: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EpisodesPage {
    #[allow(dead_code)]
    pub current_page: u32,
    pub last_page: u32,
    pub total: u32,
    #[serde(default)]
    pub data: Vec<EpisodeEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StreamInfo {
    pub url: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Player {
    pub index: usize,
    pub name: String,
    pub path: String,
    pub iframe_url: String,
}

#[derive(Debug, Serialize)]
pub struct EpisodeDownload {
    pub number: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolution: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub segments: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connections: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DownloadReport {
    pub title: String,
    pub slug: String,
    pub directory: String,
    pub dry_run: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    pub downloaded: usize,
    pub failed: usize,
    pub episodes: Vec<EpisodeDownload>,
}
