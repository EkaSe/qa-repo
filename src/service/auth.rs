//! Project bearer authentication; provisioning requires administrator DB access.
use super::catalogs::{ApiError, failure, storage};
use crate::local_identity::{Attribution, AttributionSource, UserIdentity};
use axum::{
    Extension, Json,
    extract::{Request, State},
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AuthMode {
    #[default]
    Local,
    Token,
}
#[derive(Debug, Clone, Serialize)]
pub struct Actor {
    pub id: Uuid,
    pub identity: UserIdentity,
}
impl Actor {
    pub fn attribution(&self) -> Result<Attribution, ApiError> {
        let mut value = Attribution::new(self.identity.clone()).map_err(|_| {
            failure(
                StatusCode::INTERNAL_SERVER_ERROR,
                "invalid_actor",
                "Stored actor is invalid",
            )
        })?;
        value.source = AttributionSource::ServiceAuthenticated;
        value.actor_id = Some(self.id);
        Ok(value)
    }
}
fn unauthorized() -> ApiError {
    failure(
        StatusCode::UNAUTHORIZED,
        "unauthorized",
        "A valid project bearer token is required",
    )
}
pub fn valid_token(token: &str) -> bool {
    token.len() == 68
        && token.starts_with("qar_")
        && token[4..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
pub async fn create_actor(pool: &PgPool, identity: UserIdentity) -> Result<Actor, ApiError> {
    identity.validate().map_err(|_| {
        failure(
            StatusCode::BAD_REQUEST,
            "invalid_actor",
            "Expected nonempty name/email without control characters",
        )
    })?;
    let id = Uuid::new_v4();
    let kind = serde_json::to_value(identity.kind).unwrap();
    sqlx::query("INSERT INTO actors(id,name,email,kind) VALUES($1,$2,$3,$4)")
        .bind(id)
        .bind(&identity.name)
        .bind(&identity.email)
        .bind(kind.as_str().unwrap())
        .execute(pool)
        .await
        .map_err(storage)?;
    Ok(Actor { id, identity })
}
/// Secret is returned only to the provisioning caller, never an HTTP endpoint.
pub async fn issue(pool: &PgPool, actor: Uuid, project: Uuid) -> Result<(Uuid, String), ApiError> {
    let secret = format!("qar_{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let hash = Sha256::digest(secret.as_bytes()).to_vec();
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO access_tokens(id,actor_id,project_id,token_hash) VALUES($1,$2,$3,$4)")
        .bind(id)
        .bind(actor)
        .bind(project)
        .bind(hash)
        .execute(pool)
        .await
        .map_err(storage)?;
    Ok((id, secret))
}
pub async fn revoke(pool: &PgPool, id: Uuid) -> Result<(), ApiError> {
    let result = sqlx::query(
        "UPDATE access_tokens SET revoked_at=COALESCE(revoked_at,clock_timestamp()) WHERE id=$1",
    )
    .bind(id)
    .execute(pool)
    .await
    .map_err(storage)?;
    if result.rows_affected() != 1 {
        return Err(super::catalogs::missing());
    }
    Ok(())
}
pub async fn authenticate(pool: &PgPool, project: Uuid, secret: &str) -> Result<Actor, ApiError> {
    if !valid_token(secret) {
        return Err(unauthorized());
    }
    let hash = Sha256::digest(secret.as_bytes()).to_vec();
    let row:Option<(Uuid,Uuid,String,String,String)>=sqlx::query_as("SELECT t.project_id,a.id,a.name,a.email,a.kind FROM access_tokens t JOIN actors a ON a.id=t.actor_id WHERE t.token_hash=$1 AND t.revoked_at IS NULL")
        .bind(hash).fetch_optional(pool).await.map_err(storage)?;
    let (scope, id, name, email, kind) = row.ok_or_else(unauthorized)?;
    if scope != project {
        return Err(failure(
            StatusCode::FORBIDDEN,
            "project_forbidden",
            "Token does not grant access to this project",
        ));
    }
    let kind = serde_json::from_value(serde_json::Value::String(kind)).map_err(|_| {
        failure(
            StatusCode::INTERNAL_SERVER_ERROR,
            "invalid_actor",
            "Stored actor kind is invalid",
        )
    })?;
    Ok(Actor {
        id,
        identity: UserIdentity { name, email, kind },
    })
}
pub(crate) async fn guard(
    State(pool): State<PgPool>,
    mode: Option<Extension<AuthMode>>,
    mut request: Request,
    next: Next,
) -> Response {
    if request.headers().contains_key("origin") {
        return (StatusCode::FORBIDDEN,Json(serde_json::json!({"code":"browser_origin_rejected","message":"Use the CLI API without browser Origin headers"}))).into_response();
    }
    let mode = mode.map(|Extension(m)| m).unwrap_or_default();
    if mode == AuthMode::Local {
        if request.headers().contains_key("authorization") {
            return failure(
                StatusCode::CONFLICT,
                "auth_mode_mismatch",
                "This service uses local identity; enable token mode before using credentials",
            )
            .into_response();
        }
        return next.run(request).await;
    }
    let project = request
        .uri()
        .path()
        .strip_prefix("/api/projects/")
        .and_then(|p| p.split('/').next())
        .and_then(|p| p.parse::<Uuid>().ok());
    let Some(project) = project else {
        return failure(
            StatusCode::FORBIDDEN,
            "admin_required",
            "Project provisioning requires the database administrator CLI",
        )
        .into_response();
    };
    let secret = if request.headers().get_all("authorization").iter().count() == 1 {
        request
            .headers()
            .get("authorization")
            .and_then(|h| h.to_str().ok())
            .and_then(|h| h.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .map(|(_, secret)| secret)
    } else {
        None
    };
    let actor = match secret {
        Some(secret) => authenticate(&pool, project, secret).await,
        None => Err(unauthorized()),
    };
    match actor {
        Ok(actor) => {
            request.extensions_mut().insert(actor);
            next.run(request).await
        }
        Err(error) => {
            let mut response = error.into_response();
            if response.status() == StatusCode::UNAUTHORIZED {
                response.headers_mut().insert(
                    "www-authenticate",
                    axum::http::HeaderValue::from_static("Bearer"),
                );
            }
            response
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn local_mode_rejects_credentials_without_database_access() {
        use tower::ServiceExt;
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://127.0.0.1:1/unused")
            .unwrap();
        let app = axum::Router::new()
            .route(
                "/api/projects/{project}",
                axum::routing::get(|| async { "unexpected" }),
            )
            .route_layer(axum::middleware::from_fn_with_state(pool, guard))
            .layer(Extension(AuthMode::Local));
        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/projects/{}", Uuid::new_v4()))
                    .header("authorization", "Bearer secret")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
    }
    #[tokio::test]
    async fn malformed_credentials_fail_without_database_access_or_echo() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://127.0.0.1:1/unused")
            .unwrap();
        for secret in ["", "secret-password", "Bearer secret", "qar_\n"] {
            let error = authenticate(&pool, Uuid::new_v4(), secret)
                .await
                .unwrap_err();
            assert_eq!(error.code, "unauthorized");
            assert!(!error.message.contains("secret"));
        }
    }
}
