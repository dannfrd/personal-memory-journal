use chrono::{Datelike, NaiveDateTime, TimeZone, Utc};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostImageDto {
    pub image_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CountDto {
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryDto {
    pub id: String,
    pub title: Option<String>,
    pub cover_image_url: String,
    pub hero_image_url: Option<String>,
    pub frame_style: String,
    pub description: String,
    pub memory_date: String,
    pub location: Option<String>,
    pub mood: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub post_images: Vec<PostImageDto>,
    pub likes: Vec<CountDto>,
    pub comments: Vec<CountDto>,
}

impl MemoryDto {
    pub fn like_count(&self) -> i64 {
        self.likes.first().map(|c| c.count).unwrap_or(0)
    }

    pub fn comment_count(&self) -> i64 {
        self.comments.first().map(|c| c.count).unwrap_or(0)
    }

    pub fn formatted_date(&self) -> String {
        format_indonesian_date(&self.memory_date)
    }

    pub fn input_date(&self) -> String {
        self.memory_date.split('T').next().unwrap_or("").to_string()
    }

    pub fn slug(&self) -> String {
        get_memory_slug(
            &self.id,
            self.title.as_deref(),
            self.location.as_deref(),
            Some(&self.description),
        )
    }

    pub fn url(&self) -> String {
        get_memory_url(
            &self.id,
            self.title.as_deref(),
            self.location.as_deref(),
            Some(&self.description),
        )
    }

    pub fn display_title(&self) -> String {
        if let Some(t) = &self.title {
            let trimmed = t.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        truncate_chars(&self.description, 60)
    }

    pub fn hero_src(&self) -> &str {
        self.hero_image_url
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&self.cover_image_url)
    }

    pub fn paragraphs(&self) -> Vec<String> {
        self.description
            .split('\n')
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
            .map(|p| p.to_string())
            .collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommentDto {
    pub id: String,
    pub post_id: String,
    pub parent_id: Option<String>,
    pub username: String,
    pub content: String,
    pub created_at: String,
}

impl CommentDto {
    pub fn formatted_date(&self) -> String {
        format_indonesian_date(&self.created_at)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminCommentMemoryDto {
    pub id: String,
    pub title: Option<String>,
    pub description: String,
}

impl AdminCommentMemoryDto {
    pub fn url(&self) -> String {
        get_memory_url(&self.id, self.title.as_deref(), None, Some(&self.description))
    }

    pub fn label(&self) -> String {
        if let Some(t) = &self.title {
            let trimmed = t.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        let short = truncate_chars(&self.description, 40);
        if self.description.chars().count() > 40 {
            format!("{short}…")
        } else {
            short
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminCommentDto {
    pub id: String,
    pub post_id: String,
    pub parent_id: Option<String>,
    pub username: String,
    pub content: String,
    pub created_at: String,
    pub memory: Option<AdminCommentMemoryDto>,
}

impl AdminCommentDto {
    pub fn formatted_date(&self) -> String {
        format_indonesian_date(&self.created_at)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryMutationPayload {
    pub title: Option<String>,
    #[serde(alias = "cover_image_url")]
    pub cover_image_url: String,
    #[serde(alias = "hero_image_url")]
    pub hero_image_url: Option<String>,
    #[serde(alias = "frame_style")]
    pub frame_style: Option<String>,
    pub description: String,
    #[serde(alias = "memory_date")]
    pub memory_date: String,
    pub location: Option<String>,
    pub mood: Option<String>,
    #[serde(default, alias = "gallery_images")]
    pub gallery_images: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LikePayload {
    #[serde(alias = "session_identifier")]
    pub session_identifier: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentPayload {
    pub username: String,
    pub content: String,
    #[serde(alias = "parent_id")]
    pub parent_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginPayload {
    pub email: String,
    pub password: String,
    #[serde(alias = "turnstile_token")]
    pub turnstile_token: String,
}

pub fn naive_to_iso_utc(dt: NaiveDateTime) -> String {
    Utc.from_utc_datetime(&dt)
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn parse_iso_to_naive_utc(raw: &str) -> Result<NaiveDateTime, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("memoryDate is required".to_string());
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(trimmed) {
        return Ok(dt.with_timezone(&Utc).naive_utc());
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        if let Some(dt) = date.and_hms_opt(0, 0, 0) {
            return Ok(dt);
        }
    }
    if let Ok(dt) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S%.f") {
        return Ok(dt);
    }
    Err(format!("Invalid memoryDate format: {trimmed}"))
}

pub fn format_indonesian_date(iso: &str) -> String {
    let parsed_date = chrono::DateTime::parse_from_rfc3339(iso)
        .map(|dt| dt.date_naive())
        .or_else(|_| chrono::NaiveDate::parse_from_str(iso.split('T').next().unwrap_or(iso), "%Y-%m-%d"));

    match parsed_date {
        Ok(d) => {
            let month = match d.month() {
                1 => "Januari",
                2 => "Februari",
                3 => "Maret",
                4 => "April",
                5 => "Mei",
                6 => "Juni",
                7 => "Juli",
                8 => "Agustus",
                9 => "September",
                10 => "Oktober",
                11 => "November",
                12 => "Desember",
                _ => "",
            };
            format!("{} {} {}", d.day(), month, d.year())
        }
        Err(_) => iso.to_string(),
    }
}

pub fn slugify_text(text: &str) -> String {
    let normalized: String = text
        .nfkd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .collect::<String>()
        .to_lowercase();

    let cleaned: String = normalized
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c.is_ascii_whitespace() || c == '-' {
                c
            } else {
                ' '
            }
        })
        .collect();

    let joined = cleaned
        .split_whitespace()
        .take(7)
        .collect::<Vec<_>>()
        .join("-");

    let mut collapsed = String::with_capacity(joined.len());
    let mut prev_dash = false;
    for ch in joined.chars() {
        if ch == '-' {
            if !prev_dash {
                collapsed.push('-');
                prev_dash = true;
            }
        } else {
            collapsed.push(ch);
            prev_dash = false;
        }
    }

    collapsed.trim_matches('-').to_string()
}

pub fn get_memory_slug(
    id: &str,
    title: Option<&str>,
    location: Option<&str>,
    description: Option<&str>,
) -> String {
    let base = title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| location.map(str::trim).filter(|s| !s.is_empty()))
        .or_else(|| description.map(str::trim).filter(|s| !s.is_empty()))
        .unwrap_or("memori");

    let slug = slugify_text(base);
    if slug.is_empty() {
        id.to_string()
    } else {
        slug
    }
}

pub fn get_memory_url(
    id: &str,
    title: Option<&str>,
    location: Option<&str>,
    description: Option<&str>,
) -> String {
    let slug = get_memory_slug(id, title, location, description);
    let encoded = utf8_percent_encode(&slug, NON_ALPHANUMERIC)
        .to_string()
        .replace("%2D", "-");
    format!("/memories/{encoded}")
}

pub fn is_valid_uuid(value: &str) -> bool {
    uuid::Uuid::parse_str(value).is_ok()
}

pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}...")
    } else {
        collected
    }
}

pub fn hash_string_js(input: &str) -> u32 {
    let mut hash: i32 = 0;
    for code_unit in input.encode_utf16() {
        hash = hash.wrapping_mul(31).wrapping_add(code_unit as i32);
    }
    hash.unsigned_abs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugify_matches_js_implementation() {
        assert_eq!(slugify_text("Senja di Pantai Bali!"), "senja-di-pantai-bali");
        assert_eq!(
            slugify_text("Satu Dua Tiga Empat Lima Enam Tujuh Delapan"),
            "satu-dua-tiga-empat-lima-enam-tujuh"
        );
        assert_eq!(slugify_text("Café & Crème"), "cafe-creme");
    }

    #[test]
    fn indonesian_date_formats_correctly() {
        assert_eq!(
            format_indonesian_date("2026-03-20T00:00:00.000Z"),
            "20 Maret 2026"
        );
        assert_eq!(
            format_indonesian_date("2025-12-05"),
            "5 Desember 2025"
        );
    }
}
