use chrono::{NaiveDateTime, Utc};
use sqlx::{postgres::PgRow, FromRow, PgPool, Row};
use std::collections::HashMap;
use uuid::Uuid;

use crate::models::{
    get_memory_slug, is_valid_uuid, naive_to_iso_utc, parse_iso_to_naive_utc, AdminCommentDto,
    AdminCommentMemoryDto, CommentDto, CountDto, MemoryDto, MemoryMutationPayload, PostImageDto,
};

#[derive(Clone)]
pub struct MemoryRepository {
    pool: PgPool,
}

#[derive(Debug)]
struct PostRow {
    id: String,
    title: Option<String>,
    cover_image_url: String,
    hero_image_url: Option<String>,
    frame_style: Option<String>,
    description: String,
    memory_date: NaiveDateTime,
    location: Option<String>,
    mood: Option<String>,
    created_at: NaiveDateTime,
    updated_at: NaiveDateTime,
    like_count: i64,
    comment_count: i64,
}

impl<'r> FromRow<'r, PgRow> for PostRow {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            title: row.try_get("title")?,
            cover_image_url: row.try_get("cover_image_url")?,
            hero_image_url: row.try_get("hero_image_url")?,
            frame_style: row.try_get("frame_style")?,
            description: row.try_get("description")?,
            memory_date: row.try_get("memory_date")?,
            location: row.try_get("location")?,
            mood: row.try_get("mood")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
            like_count: row.try_get("like_count")?,
            comment_count: row.try_get("comment_count")?,
        })
    }
}

#[derive(Debug)]
struct PostImageRow {
    post_id: String,
    image_url: String,
}

impl<'r> FromRow<'r, PgRow> for PostImageRow {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            post_id: row.try_get("post_id")?,
            image_url: row.try_get("image_url")?,
        })
    }
}

#[derive(Debug)]
struct CommentRow {
    id: String,
    post_id: String,
    parent_id: Option<String>,
    username: String,
    content: String,
    created_at: NaiveDateTime,
}

impl<'r> FromRow<'r, PgRow> for CommentRow {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            post_id: row.try_get("post_id")?,
            parent_id: row.try_get("parent_id")?,
            username: row.try_get("username")?,
            content: row.try_get("content")?,
            created_at: row.try_get("created_at")?,
        })
    }
}

#[derive(Debug)]
struct AdminCommentRow {
    id: String,
    post_id: String,
    parent_id: Option<String>,
    username: String,
    content: String,
    created_at: NaiveDateTime,
    memory_id: Option<String>,
    memory_title: Option<String>,
    memory_description: Option<String>,
}

impl<'r> FromRow<'r, PgRow> for AdminCommentRow {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            post_id: row.try_get("post_id")?,
            parent_id: row.try_get("parent_id")?,
            username: row.try_get("username")?,
            content: row.try_get("content")?,
            created_at: row.try_get("created_at")?,
            memory_id: row.try_get("memory_id")?,
            memory_title: row.try_get("memory_title")?,
            memory_description: row.try_get("memory_description")?,
        })
    }
}

impl MemoryRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn ping(&self) -> Result<(), sqlx::Error> {
        sqlx::query_scalar::<_, i32>("SELECT 1")
            .fetch_one(&self.pool)
            .await?;
        Ok(())
    }

    async fn hydrate_memories(&self, rows: Vec<PostRow>) -> Result<Vec<MemoryDto>, sqlx::Error> {
        if rows.is_empty() {
            return Ok(Vec::new());
        }

        let ids: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
        let image_rows = sqlx::query_as::<_, PostImageRow>(
            r#"
            SELECT post_id, image_url
            FROM post_images
            WHERE post_id = ANY($1)
            ORDER BY sort_order ASC, created_at ASC
            "#,
        )
        .bind(&ids)
        .fetch_all(&self.pool)
        .await?;

        let mut images_map: HashMap<String, Vec<PostImageDto>> = HashMap::new();
        for img in image_rows {
            images_map
                .entry(img.post_id)
                .or_default()
                .push(PostImageDto {
                    image_url: img.image_url,
                });
        }

        Ok(rows
            .into_iter()
            .map(|r| {
                let post_images = images_map.remove(&r.id).unwrap_or_default();
                MemoryDto {
                    id: r.id,
                    title: r.title,
                    cover_image_url: r.cover_image_url,
                    hero_image_url: r.hero_image_url,
                    frame_style: r.frame_style.unwrap_or_else(|| "minimal".to_string()),
                    description: r.description,
                    memory_date: naive_to_iso_utc(r.memory_date),
                    location: r.location,
                    mood: r.mood,
                    created_at: naive_to_iso_utc(r.created_at),
                    updated_at: naive_to_iso_utc(r.updated_at),
                    post_images,
                    likes: vec![CountDto {
                        count: r.like_count,
                    }],
                    comments: vec![CountDto {
                        count: r.comment_count,
                    }],
                }
            })
            .collect())
    }

    pub async fn list_memories(
        &self,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<MemoryDto>, sqlx::Error> {
        let rows = sqlx::query_as::<_, PostRow>(
            r#"
            SELECT
                p.id,
                p.title,
                p.cover_image_url,
                p.hero_image_url,
                p.frame_style,
                p.description,
                p.memory_date,
                p.location,
                p.mood,
                p.created_at,
                p.updated_at,
                (SELECT COUNT(*) FROM likes l WHERE l.post_id = p.id) AS like_count,
                (SELECT COUNT(*) FROM comments c WHERE c.post_id = p.id) AS comment_count
            FROM posts p
            ORDER BY p.memory_date DESC
            LIMIT $1 OFFSET $2
            "#,
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?;

        self.hydrate_memories(rows).await
    }

    pub async fn get_memory_by_id_or_slug(
        &self,
        id_or_slug: &str,
    ) -> Result<Option<MemoryDto>, sqlx::Error> {
        if is_valid_uuid(id_or_slug) {
            let row = sqlx::query_as::<_, PostRow>(
                r#"
                SELECT
                    p.id,
                    p.title,
                    p.cover_image_url,
                    p.hero_image_url,
                    p.frame_style,
                    p.description,
                    p.memory_date,
                    p.location,
                    p.mood,
                    p.created_at,
                    p.updated_at,
                    (SELECT COUNT(*) FROM likes l WHERE l.post_id = p.id) AS like_count,
                    (SELECT COUNT(*) FROM comments c WHERE c.post_id = p.id) AS comment_count
                FROM posts p
                WHERE p.id = $1
                LIMIT 1
                "#,
            )
            .bind(id_or_slug)
            .fetch_optional(&self.pool)
            .await?;

            if let Some(r) = row {
                let mut hydrated = self.hydrate_memories(vec![r]).await?;
                return Ok(hydrated.pop());
            }
        }

        let normalized = id_or_slug.to_lowercase();
        let all = self.list_memories(500, 0).await?;
        for mem in all {
            let slug = get_memory_slug(
                &mem.id,
                mem.title.as_deref(),
                mem.location.as_deref(),
                Some(&mem.description),
            );
            let id_lower = mem.id.to_lowercase();
            let short_id = &id_lower[..id_lower.len().min(8)];
            if slug == normalized
                || format!("{slug}-{short_id}") == normalized
                || id_lower == normalized
                || id_lower.starts_with(&normalized)
            {
                return Ok(Some(mem));
            }
        }

        Ok(None)
    }

    pub async fn create_memory(&self, payload: &MemoryMutationPayload) -> Result<String, String> {
        let cover_image_url = payload.cover_image_url.trim();
        if cover_image_url.is_empty() {
            return Err("coverImageUrl is required".to_string());
        }
        let description = payload.description.trim();
        if description.is_empty() {
            return Err("description is required".to_string());
        }
        let memory_date = parse_iso_to_naive_utc(&payload.memory_date)?;

        let id = Uuid::new_v4().to_string();
        let now = Utc::now().naive_utc();
        let frame_style = payload
            .frame_style
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("minimal");

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("Database error: {e}"))?;

        sqlx::query(
            r#"
            INSERT INTO posts (
                id, title, cover_image_url, hero_image_url, frame_style,
                description, memory_date, location, mood, created_at, updated_at
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
            "#,
        )
        .bind(&id)
        .bind(payload.title.as_deref().filter(|s| !s.trim().is_empty()))
        .bind(cover_image_url)
        .bind(
            payload
                .hero_image_url
                .as_deref()
                .filter(|s| !s.trim().is_empty()),
        )
        .bind(frame_style)
        .bind(description)
        .bind(memory_date)
        .bind(payload.location.as_deref().filter(|s| !s.trim().is_empty()))
        .bind(payload.mood.as_deref().filter(|s| !s.trim().is_empty()))
        .bind(now)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Failed to create memory: {e}"))?;

        for (idx, img_url) in payload.gallery_images.iter().enumerate() {
            let trimmed = img_url.trim();
            if trimmed.is_empty() {
                continue;
            }
            let img_id = Uuid::new_v4().to_string();
            sqlx::query(
                r#"
                INSERT INTO post_images (id, post_id, image_url, sort_order, created_at)
                VALUES ($1, $2, $3, $4, $5)
                "#,
            )
            .bind(&img_id)
            .bind(&id)
            .bind(trimmed)
            .bind((idx + 1) as i32)
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("Failed to save gallery image: {e}"))?;
        }

        tx.commit()
            .await
            .map_err(|e| format!("Failed to commit transaction: {e}"))?;

        Ok(id)
    }

    pub async fn update_memory(
        &self,
        id: &str,
        payload: &MemoryMutationPayload,
    ) -> Result<bool, String> {
        let cover_image_url = payload.cover_image_url.trim();
        if cover_image_url.is_empty() {
            return Err("coverImageUrl is required".to_string());
        }
        let description = payload.description.trim();
        if description.is_empty() {
            return Err("description is required".to_string());
        }
        let memory_date = parse_iso_to_naive_utc(&payload.memory_date)?;

        let now = Utc::now().naive_utc();
        let frame_style = payload
            .frame_style
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("minimal");

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| format!("Database error: {e}"))?;

        let result = sqlx::query(
            r#"
            UPDATE posts
            SET title = $2,
                cover_image_url = $3,
                hero_image_url = $4,
                frame_style = $5,
                description = $6,
                memory_date = $7,
                location = $8,
                mood = $9,
                updated_at = $10
            WHERE id = $1
            "#,
        )
        .bind(id)
        .bind(payload.title.as_deref().filter(|s| !s.trim().is_empty()))
        .bind(cover_image_url)
        .bind(
            payload
                .hero_image_url
                .as_deref()
                .filter(|s| !s.trim().is_empty()),
        )
        .bind(frame_style)
        .bind(description)
        .bind(memory_date)
        .bind(payload.location.as_deref().filter(|s| !s.trim().is_empty()))
        .bind(payload.mood.as_deref().filter(|s| !s.trim().is_empty()))
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Failed to update memory: {e}"))?;

        if result.rows_affected() == 0 {
            return Ok(false);
        }

        sqlx::query("DELETE FROM post_images WHERE post_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("Failed to update gallery images: {e}"))?;

        for (idx, img_url) in payload.gallery_images.iter().enumerate() {
            let trimmed = img_url.trim();
            if trimmed.is_empty() {
                continue;
            }
            let img_id = Uuid::new_v4().to_string();
            sqlx::query(
                r#"
                INSERT INTO post_images (id, post_id, image_url, sort_order, created_at)
                VALUES ($1, $2, $3, $4, $5)
                "#,
            )
            .bind(&img_id)
            .bind(id)
            .bind(trimmed)
            .bind((idx + 1) as i32)
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("Failed to insert gallery image: {e}"))?;
        }

        tx.commit()
            .await
            .map_err(|e| format!("Failed to commit transaction: {e}"))?;

        Ok(true)
    }

    pub async fn delete_memory(&self, id: &str) -> Result<bool, sqlx::Error> {
        let res = sqlx::query("DELETE FROM posts WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn add_like(&self, post_id: &str, session_id: &str) -> Result<(), sqlx::Error> {
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().naive_utc();
        sqlx::query(
            r#"
            INSERT INTO likes (id, post_id, session_identifier, created_at)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (post_id, session_identifier) DO NOTHING
            "#,
        )
        .bind(&id)
        .bind(post_id)
        .bind(session_id)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn remove_like(&self, post_id: &str, session_id: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM likes WHERE post_id = $1 AND session_identifier = $2")
            .bind(post_id)
            .bind(session_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn has_liked(&self, post_id: &str, session_id: &str) -> Result<bool, sqlx::Error> {
        let exists = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM likes WHERE post_id = $1 AND session_identifier = $2)",
        )
        .bind(post_id)
        .bind(session_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(exists)
    }

    pub async fn list_comments(
        &self,
        post_id: &str,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<CommentDto>, sqlx::Error> {
        let rows = sqlx::query_as::<_, CommentRow>(
            r#"
            SELECT id, post_id, parent_id, username, content, created_at
            FROM comments
            WHERE post_id = $1
            ORDER BY created_at ASC
            LIMIT $2 OFFSET $3
            "#,
        )
        .bind(post_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| CommentDto {
                id: r.id,
                post_id: r.post_id,
                parent_id: r.parent_id,
                username: r.username,
                content: r.content,
                created_at: naive_to_iso_utc(r.created_at),
            })
            .collect())
    }

    pub async fn create_comment(
        &self,
        post_id: &str,
        username: &str,
        content: &str,
        parent_id: Option<&str>,
    ) -> Result<CommentDto, String> {
        let username = username.trim();
        let content = content.trim();
        if username.is_empty() {
            return Err("username is required".to_string());
        }
        if content.is_empty() {
            return Err("content is required".to_string());
        }
        if username.chars().count() > 50 {
            return Err("username max length is 50 characters".to_string());
        }

        let id = Uuid::new_v4().to_string();
        let now = Utc::now().naive_utc();
        let parent_clean = parent_id.map(str::trim).filter(|s| !s.is_empty());

        sqlx::query(
            r#"
            INSERT INTO comments (id, post_id, parent_id, username, content, created_at)
            VALUES ($1, $2, $3, $4, $5, $6)
            "#,
        )
        .bind(&id)
        .bind(post_id)
        .bind(parent_clean)
        .bind(username)
        .bind(content)
        .bind(now)
        .execute(&self.pool)
        .await
        .map_err(|e| format!("Failed to create comment: {e}"))?;

        Ok(CommentDto {
            id,
            post_id: post_id.to_string(),
            parent_id: parent_clean.map(|s| s.to_string()),
            username: username.to_string(),
            content: content.to_string(),
            created_at: naive_to_iso_utc(now),
        })
    }

    pub async fn delete_comment(&self, comment_id: &str) -> Result<Option<String>, sqlx::Error> {
        let post_id = sqlx::query_scalar::<_, String>(
            "DELETE FROM comments WHERE id = $1 RETURNING post_id",
        )
        .bind(comment_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(post_id)
    }

    pub async fn list_admin_comments(
        &self,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<AdminCommentDto>, sqlx::Error> {
        let rows = sqlx::query_as::<_, AdminCommentRow>(
            r#"
            SELECT
                c.id,
                c.post_id,
                c.parent_id,
                c.username,
                c.content,
                c.created_at,
                p.id AS memory_id,
                p.title AS memory_title,
                p.description AS memory_description
            FROM comments c
            LEFT JOIN posts p ON p.id = c.post_id
            ORDER BY c.created_at DESC
            LIMIT $1 OFFSET $2
            "#,
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| {
                let memory = r.memory_id.map(|mid| {
                    let desc = r.memory_description.unwrap_or_default();
                    let short: String = desc.chars().take(120).collect();
                    AdminCommentMemoryDto {
                        id: mid,
                        title: r.memory_title,
                        description: short,
                    }
                });
                AdminCommentDto {
                    id: r.id,
                    post_id: r.post_id,
                    parent_id: r.parent_id,
                    username: r.username,
                    content: r.content,
                    created_at: naive_to_iso_utc(r.created_at),
                    memory,
                }
            })
            .collect())
    }
}
