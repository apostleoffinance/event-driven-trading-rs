use std::sync::Arc;
use axum::{extract::{Query,State},http::{HeaderMap,StatusCode},routing::{get,post},Json,Router};
use serde::Deserialize;
use super::{CTraderEnvelope,CTraderMarketData};

#[derive(Clone)]
struct HttpState{data:CTraderMarketData,token:Arc<String>}
fn authorized(headers:&HeaderMap,expected:&str)->bool{
 let Some(value)=headers.get(axum::http::header::AUTHORIZATION).and_then(|v|v.to_str().ok()) else{return false};
 let supplied=value.strip_prefix("Bearer ").unwrap_or("");
 let a=supplied.as_bytes();let b=expected.as_bytes();
 let mut diff=a.len()^b.len();
 for i in 0..a.len().max(b.len()){diff|=(a.get(i).copied().unwrap_or(0)^b.get(i).copied().unwrap_or(0)) as usize;}
 diff==0 && !expected.is_empty()
}
async fn ingest(State(s):State<HttpState>,headers:HeaderMap,Json(event):Json<CTraderEnvelope>)->Result<StatusCode,(StatusCode,&'static str)>{
 if !authorized(&headers,&s.token){return Err((StatusCode::UNAUTHORIZED,"unauthorized"))}
 s.data.ingest(event,chrono::Utc::now().timestamp_millis()).await.map_err(|_|(StatusCode::BAD_REQUEST,"invalid cTrader event"))?;
 Ok(StatusCode::ACCEPTED)
}
async fn health(State(s):State<HttpState>)->Json<super::FeedHealth>{Json(s.data.health(chrono::Utc::now().timestamp_millis()).await)}
#[derive(Deserialize)] struct QuoteQuery{account_id:String,instrument:String}
async fn quote(State(s):State<HttpState>,headers:HeaderMap,Query(q):Query<QuoteQuery>)->Result<Json<super::QuoteSnapshot>,StatusCode>{
 if !authorized(&headers,&s.token){return Err(StatusCode::UNAUTHORIZED)}
 s.data.quote(&q.account_id,&q.instrument).await.map(Json).ok_or(StatusCode::NOT_FOUND)
}
pub fn router(data:CTraderMarketData,ingest_token:String)->Router{
 let state=HttpState{data,token:Arc::new(ingest_token)};
 Router::new().route("/internal/v1/market-data/ctrader/events",post(ingest))
 .route("/api/v1/market-data/ctrader/health",get(health))
 .route("/api/v1/market-data/ctrader/quote",get(quote)).with_state(state)
}
