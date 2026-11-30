use crate::state::AppState;
use axum::{extract::State, Json};
use serde_json::{json, Value};

/// POST /api/auth/verify/
/// 本身已由 token_auth_middleware 校验：能进到这里说明令牌有效或未启用校验
pub async fn verify_token(State(state): State<AppState>) -> Json<Value> {
    let configured = !state.config.api_token.is_empty();
    Json(json!({
        "success": true,
        "token_configured": configured,
        "message": if configured {
            "令牌有效"
        } else {
            "后端未启用令牌校验（NASMUSIC_API_TOKEN 为空）"
        }
    }))
}
