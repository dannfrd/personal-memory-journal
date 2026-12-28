use askama::Template;
use axum::{
    extract::{Path as AxumPath, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
};
use serde::Serialize;

use crate::auth::is_admin_authenticated;
use crate::models::{hash_string_js, truncate_chars, AdminCommentDto, MemoryDto};
use crate::state::AppState;

pub struct HtmlTemplate<T>(pub T);

impl<T: Template> IntoResponse for HtmlTemplate<T> {
    fn into_response(self) -> Response {
        match self.0.render() {
            Ok(html) => Html(html).into_response(),
            Err(err) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to render template: {err}"),
            )
                .into_response(),
        }
    }
}

fn safe_json_for_script<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value)
        .unwrap_or_else(|_| "null".to_string())
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
}

pub struct CollageItem {
    pub src: String,
    pub offset: i32,
    pub rotate: i32,
    pub scale: String,
    pub hide_mobile: bool,
}

fn build_collage_items(memories: &[MemoryDto]) -> Vec<CollageItem> {
    let mut all_images: Vec<String> = Vec::new();
    for m in memories {
        if !m.cover_image_url.trim().is_empty() {
            all_images.push(m.cover_image_url.clone());
        }
        for img in &m.post_images {
            if !img.image_url.trim().is_empty() {
                all_images.push(img.image_url.clone());
            }
        }
    }

    if all_images.is_empty() {
        return Vec::new();
    }

    let mut filled = Vec::with_capacity(15);
    while filled.len() < 15 {
        for src in &all_images {
            filled.push(src.clone());
            if filled.len() >= 15 {
                break;
            }
        }
    }

    filled
        .into_iter()
        .enumerate()
        .map(|(idx, src)| {
            let h = hash_string_js(&format!("{src}-{idx}"));
            let offset = (h % 21) as i32 - 10;
            let rotate = ((h >> 4) % 11) as i32 - 5;
            let scale_val = 0.98 + ((h % 10) as f32) / 100.0;
            CollageItem {
                src,
                offset,
                rotate,
                scale: format!("{scale_val:.2}"),
                hide_mobile: idx % 3 == 0,
            }
        })
        .collect()
}

#[derive(Template)]
#[template(path = "home.html")]
struct HomeTemplate {
    memories: Vec<MemoryDto>,
    featured_memories: Vec<MemoryDto>,
    collage_items: Vec<CollageItem>,
    memories_json: String,
    error_message: Option<String>,
}

#[derive(Template)]
#[template(path = "memory_detail.html")]
struct MemoryDetailTemplate {
    page_title: String,
    meta_description: String,
    og_image: String,
    memory: MemoryDto,
    paragraphs: Vec<String>,
    all_images: Vec<String>,
    all_images_json: String,
    memory_json: String,
    prev_memory: Option<MemoryDto>,
    next_memory: Option<MemoryDto>,
}

#[derive(Template)]
#[template(path = "admin_login.html")]
struct AdminLoginTemplate {
    turnstile_site_key: String,
}

#[derive(Template)]
#[template(path = "admin_posts.html")]
struct AdminPostsTemplate {
    active_tab: &'static str,
    posts: Vec<MemoryDto>,
    error_message: Option<String>,
}

#[derive(Template)]
#[template(path = "admin_post_form.html")]
struct AdminPostFormTemplate {
    active_tab: &'static str,
    is_editing: bool,
    page_heading: &'static str,
    page_subtitle: &'static str,
    memory_id: String,
    title: String,
    description: String,
    date: String,
    location: String,
    mood: String,
    frame_style: String,
    initial_json: String,
}

#[derive(Template)]
#[template(path = "admin_comments.html")]
struct AdminCommentsTemplate {
    active_tab: &'static str,
    comments: Vec<AdminCommentDto>,
    error_message: Option<String>,
}

#[derive(Template)]
#[template(path = "not_found.html")]
struct NotFoundTemplate {
    title: &'static str,
    message: &'static str,
}

pub async fn home_page(State(state): State<AppState>) -> Response {
    let (memories, error_message) = match &state.repo {
        Some(repo) => match repo.list_memories(200, 0).await {
            Ok(list) => (list, None),
            Err(e) => (Vec::new(), Some(format!("Database error: {e}"))),
        },
        None => (
            Vec::new(),
            Some("Database connection is not initialized".to_string()),
        ),
    };

    let featured_memories: Vec<MemoryDto> = memories.iter().take(5).cloned().collect();
    let collage_items = build_collage_items(&memories);
    let memories_json = safe_json_for_script(&memories);

    let mut resp = HtmlTemplate(HomeTemplate {
        memories,
        featured_memories,
        collage_items,
        memories_json,
        error_message,
    })
    .into_response();

    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("public, max-age=15, stale-while-revalidate=60"),
    );
    resp
}

pub async fn memory_detail_page(
    State(state): State<AppState>,
    AxumPath(id_or_slug): AxumPath<String>,
) -> Response {
    let Some(repo) = &state.repo else {
        return not_found_response();
    };

    let memory = match repo.get_memory_by_id_or_slug(&id_or_slug).await {
        Ok(Some(m)) => m,
        _ => return not_found_response(),
    };

    let all_memories = repo.list_memories(200, 0).await.unwrap_or_default();
    let current_idx = all_memories.iter().position(|m| m.id == memory.id);
    let prev_memory = current_idx
        .and_then(|idx| idx.checked_sub(1))
        .and_then(|idx| all_memories.get(idx).cloned());
    let next_memory = current_idx.and_then(|idx| all_memories.get(idx + 1).cloned());

    let page_title = match memory.title.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(t) => format!("{t} — Lovelog"),
        None => format!("Memori {} — Lovelog", memory.formatted_date()),
    };
    let meta_description = truncate_chars(&memory.description, 157);
    let og_image = memory.cover_image_url.clone();

    let mut all_images = vec![memory.cover_image_url.clone()];
    for img in &memory.post_images {
        all_images.push(img.image_url.clone());
    }

    let paragraphs = memory.paragraphs();
    let all_images_json = safe_json_for_script(&all_images);
    let memory_json = safe_json_for_script(&memory);

    let mut resp = HtmlTemplate(MemoryDetailTemplate {
        page_title,
        meta_description,
        og_image,
        memory,
        paragraphs,
        all_images,
        all_images_json,
        memory_json,
        prev_memory,
        next_memory,
    })
    .into_response();

    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("public, max-age=15, stale-while-revalidate=60"),
    );
    resp
}

pub async fn admin_index_page() -> Redirect {
    Redirect::temporary("/admin/posts")
}

pub async fn admin_login_page(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if is_admin_authenticated(&state.config, &headers) {
        return Redirect::temporary("/admin/posts").into_response();
    }

    HtmlTemplate(AdminLoginTemplate {
        turnstile_site_key: state.config.turnstile_site_key.clone(),
    })
    .into_response()
}

pub async fn admin_posts_page(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if !is_admin_authenticated(&state.config, &headers) {
        return Redirect::temporary("/admin/login").into_response();
    }

    let (posts, error_message) = match &state.repo {
        Some(repo) => match repo.list_memories(200, 0).await {
            Ok(list) => (list, None),
            Err(e) => (Vec::new(), Some(format!("Database error: {e}"))),
        },
        None => (
            Vec::new(),
            Some("Database connection is not initialized".to_string()),
        ),
    };

    HtmlTemplate(AdminPostsTemplate {
        active_tab: "posts",
        posts,
        error_message,
    })
    .into_response()
}

pub async fn admin_new_post_page(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if !is_admin_authenticated(&state.config, &headers) {
        return Redirect::temporary("/admin/login").into_response();
    }

    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    HtmlTemplate(AdminPostFormTemplate {
        active_tab: "posts",
        is_editing: false,
        page_heading: "Tambah Memori Baru",
        page_subtitle:
            "Unggah foto sampul, tambahkan album galeri, dan tuliskan cerita di balik momen ini.",
        memory_id: String::new(),
        title: String::new(),
        description: String::new(),
        date: today,
        location: String::new(),
        mood: String::new(),
        frame_style: "minimal".to_string(),
        initial_json: "null".to_string(),
    })
    .into_response()
}

pub async fn admin_edit_post_page(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if !is_admin_authenticated(&state.config, &headers) {
        return Redirect::temporary("/admin/login").into_response();
    }

    let Some(repo) = &state.repo else {
        return not_found_response();
    };

    let memory = match repo.get_memory_by_id_or_slug(&id).await {
        Ok(Some(m)) => m,
        _ => return not_found_response(),
    };

    let initial_json = safe_json_for_script(&memory);
    HtmlTemplate(AdminPostFormTemplate {
        active_tab: "posts",
        is_editing: true,
        page_heading: "Sunting Memori",
        page_subtitle: "Perbarui foto, bingkai, atau cerita untuk memori ini.",
        memory_id: memory.id.clone(),
        title: memory.title.clone().unwrap_or_default(),
        description: memory.description.clone(),
        date: memory.input_date(),
        location: memory.location.clone().unwrap_or_default(),
        mood: memory.mood.clone().unwrap_or_default(),
        frame_style: memory.frame_style.clone(),
        initial_json,
    })
    .into_response()
}

pub async fn admin_comments_page(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if !is_admin_authenticated(&state.config, &headers) {
        return Redirect::temporary("/admin/login").into_response();
    }

    let (comments, error_message) = match &state.repo {
        Some(repo) => match repo.list_admin_comments(200, 0).await {
            Ok(list) => (list, None),
            Err(e) => (Vec::new(), Some(format!("Database error: {e}"))),
        },
        None => (
            Vec::new(),
            Some("Database connection is not initialized".to_string()),
        ),
    };

    HtmlTemplate(AdminCommentsTemplate {
        active_tab: "comments",
        comments,
        error_message,
    })
    .into_response()
}

pub async fn not_found_handler() -> Response {
    not_found_response()
}

fn not_found_response() -> Response {
    let mut resp = HtmlTemplate(NotFoundTemplate {
        title: "Halaman Tidak Ditemukan — Lovelog",
        message: "Kepingan memori atau halaman yang Anda cari tidak ditemukan.",
    })
    .into_response();
    *resp.status_mut() = StatusCode::NOT_FOUND;
    resp
}
