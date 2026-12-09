//! Authenticated, demo-only cTrader event ingestion and in-memory read model.
//! This process is the canonical market-data boundary; the Python worker is only a transport.
use std::{collections::HashMap, sync::Arc, time::Duration};
use std::sync::RwLock;
use serde::Deserialize;

use crate::{error::MarketDataError, instruments::Instrument, model::{Candle,DataClass,ProviderId,ProviderStatus,Timeframe}, provider::{CandleProvider,ProviderRequest}};

#[derive(Debug,Clone,Deserialize)]
pub struct CTraderEnvelope {
    pub schema_version:u16, pub event_id:String, pub event_type:String,
    pub provider:String, pub environment:String, pub account_id:String,
    pub instrument:String, pub occurred_at_ms:i64, pub read_only:bool,
    pub payload:serde_json::Value,
}
#[derive(Debug,Clone,Deserialize)]
struct CandlePayload { timestamp_ms:i64, open:String, high:String, low:String, close:String, #[serde(default)] volume:Option<String>, timeframe:String }
#[derive(Debug,Clone,Deserialize)]
struct QuotePayload { timestamp_ms:i64, #[serde(default)] bid:Option<String>, #[serde(default)] ask:Option<String> }
#[derive(Debug,Clone,serde::Serialize)]
pub struct QuoteSnapshot { pub instrument:String, pub account_id:String, pub bid:Option<String>, pub ask:Option<String>, pub timestamp_ms:i64, pub received_at_ms:i64, pub environment:String }
#[derive(Debug,Clone,serde::Serialize)]
pub struct FeedHealth { pub provider:&'static str, pub state:&'static str, pub environment:&'static str, pub last_event_at_ms:Option<i64>, pub age_ms:Option<i64>, pub stale_after_ms:i64, pub detail:Option<String> }

#[derive(Default)]
struct State { candles:HashMap<(String,Timeframe),Vec<Candle>>, quotes:HashMap<(String,String),QuoteSnapshot>, last_event:Option<i64>, account_id:Option<String>, connected:bool, detail:Option<String> }
#[derive(Clone)]
pub struct CTraderMarketData { state:Arc<RwLock<State>>, stale_after:Duration }
impl CTraderMarketData {
 pub fn new(stale_after:Duration)->Self { Self{state:Arc::new(RwLock::new(State::default())),stale_after} }
 pub async fn ingest(&self,e:CTraderEnvelope,now_ms:i64)->Result<(), &'static str>{
  if e.schema_version!=1 || e.provider!="ctrader" || e.environment!="demo" || !e.read_only || e.account_id.trim().is_empty() || e.instrument.trim().is_empty() || e.event_id.trim().is_empty() || e.occurred_at_ms<=0 {return Err("invalid cTrader event envelope".into())}
  let mut s=self.state.write().map_err(|_|"cTrader state lock poisoned")?;
  if s.account_id.as_ref().is_some_and(|id|id!=&e.account_id){return Err("cTrader account identity changed; restart the scoped worker".into())}
  match e.event_type.as_str(){
   "market.candle"=>{
    let p:CandlePayload=serde_json::from_value(e.payload).map_err(|_|"invalid candle payload")?;
    let tf=p.timeframe.parse::<Timeframe>().map_err(|_|"unsupported candle timeframe")?;
    let c=Candle{timestamp_ms:p.timestamp_ms,open:p.open.parse().map_err(|_|"invalid open")?,high:p.high.parse().map_err(|_|"invalid high")?,low:p.low.parse().map_err(|_|"invalid low")?,close:p.close.parse().map_err(|_|"invalid close")?,volume:p.volume.map(|v|v.parse()).transpose().map_err(|_|"invalid volume")?};
    if c.timestamp_ms<=0 || [c.open,c.high,c.low,c.close].iter().any(|v|!v.is_finite()||*v<=0.0) || c.high<c.open.max(c.close).max(c.low) || c.low>c.open.min(c.close){return Err("invalid candle values".into())}
    let rows=s.candles.entry((e.instrument.clone(),tf)).or_default();
    if let Some(existing)=rows.iter_mut().find(|x|x.timestamp_ms==c.timestamp_ms){*existing=c;}else{rows.push(c);rows.sort_by_key(|x|x.timestamp_ms);if rows.len()>2000{rows.drain(..rows.len()-2000);}}
   },
   "market.quote"=>{
    let p:QuotePayload=serde_json::from_value(e.payload).map_err(|_|"invalid quote payload")?;
    if p.timestamp_ms<=0{return Err("invalid quote timestamp".into())}
    for v in [&p.bid,&p.ask].into_iter().flatten(){let n=v.parse::<f64>().map_err(|_|"invalid quote price")?;if !n.is_finite()||n<=0.0{return Err("invalid quote price".into())}}
    if let (Some(b),Some(a))=(&p.bid,&p.ask){if a.parse::<f64>().unwrap_or(0.0)<b.parse::<f64>().unwrap_or(f64::MAX){return Err("crossed quote".into())}}
    s.quotes.insert((e.account_id.clone(),e.instrument.clone()),QuoteSnapshot{instrument:e.instrument,account_id:e.account_id.clone(),bid:p.bid,ask:p.ask,timestamp_ms:p.timestamp_ms,received_at_ms:now_ms,environment:"demo".into()});
   },
   "account.snapshot"|"instrument.snapshot"=>{},
   _=>return Err("unsupported cTrader event type".into())
  }
  s.account_id=Some(e.account_id);if e.event_type=="market.quote" || e.event_type=="market.candle" {s.last_event=Some(now_ms);s.connected=true;}s.detail=None;Ok(())
 }
 pub async fn health(&self,now_ms:i64)->FeedHealth{
  let s=self.state.read().expect("cTrader state lock poisoned");let age=s.last_event.map(|t|(now_ms-t).max(0));let stale=self.stale_after.as_millis() as i64;
  let state=if !s.connected{"disconnected"}else if age.is_none_or(|a|a>stale){"stale"}else{"available"};
  FeedHealth{provider:"ctrader",state,environment:"demo",last_event_at_ms:s.last_event,age_ms:age,stale_after_ms:stale,detail:s.detail.clone()}
 }
 pub async fn quote(&self,account:&str,instrument:&str)->Option<QuoteSnapshot>{self.state.read().expect("cTrader state lock poisoned").quotes.get(&(account.to_owned(),instrument.to_owned())).cloned()}
}
pub struct CTraderProvider { data:CTraderMarketData }
impl CTraderProvider { pub fn new(data:CTraderMarketData)->Self{Self{data}} }
#[async_trait::async_trait]
impl CandleProvider for CTraderProvider{
 fn id(&self)->ProviderId{ProviderId::CTrader}
 fn name(&self)->&'static str{"cTrader demo"}
 fn classification(&self)->DataClass{DataClass::Demo}
 fn status(&self)->ProviderStatus{let s=self.data.state.read().expect("cTrader state lock poisoned");let Some(last)=s.last_event else{return ProviderStatus::Unavailable{reason:"waiting for first authenticated demo event".into()}};if !s.connected || chrono::Utc::now().timestamp_millis()-last>self.data.stale_after.as_millis() as i64{return ProviderStatus::Unavailable{reason:"cTrader demo feed is stale or disconnected".into()}}ProviderStatus::Available}
 fn supports(&self,i:&Instrument,tf:Timeframe)->Result<(),MarketDataError>{
  if i.asset_class==crate::model::AssetClass::Forex || i.asset_class==crate::model::AssetClass::CryptoSpot || i.asset_class==crate::model::AssetClass::Commodity {Ok(())}else{Err(MarketDataError::Unsupported{provider:ProviderId::CTrader,reason:"instrument class is not enabled for cTrader demo ingestion".into()})}
 }
 async fn fetch_candles(&self,r:&ProviderRequest)->Result<Vec<Candle>,MarketDataError>{
  let s=self.data.state.read().expect("cTrader state lock poisoned");
  let rows=s.candles.get(&(r.instrument.id.to_owned(),r.timeframe)).cloned().unwrap_or_default();if rows.is_empty(){return Err(MarketDataError::ProviderUnavailable{provider:ProviderId::CTrader,reason:"no candles received for this instrument/timeframe".into()})}Ok(rows)
 }
}

pub mod http;

#[cfg(test)]
mod tests {
 use super::*;
 fn envelope(kind:&str,payload:serde_json::Value)->CTraderEnvelope{
  CTraderEnvelope{schema_version:1,event_id:"event-1".into(),event_type:kind.into(),provider:"ctrader".into(),environment:"demo".into(),account_id:"12345".into(),instrument:"EURUSD".into(),occurred_at_ms:1_800_000_000_000,read_only:true,payload}
 }
 #[tokio::test]
 async fn accepts_demo_candle_and_serves_provider_history(){
  let data=CTraderMarketData::new(Duration::from_secs(30));
  let payload=serde_json::json!({"timestamp_ms":1_800_000_000_000i64,"open":"1.08000","high":"1.08100","low":"1.07900","close":"1.08050","timeframe":"M1"});
  data.ingest(envelope("market.candle",payload),1_800_000_000_010).await.unwrap();
  let health=data.health(1_800_000_000_020).await;
  assert_eq!(health.state,"available");
  let provider=CTraderProvider::new(data);
  let instrument=crate::instruments::find("EURUSD").unwrap();
  let req=ProviderRequest{instrument,timeframe:Timeframe::M1,from_ms:None,to_ms:None,limit:10,now_ms:1_800_000_000_020};
  let rows=provider.fetch_candles(&req).await.unwrap();
  assert_eq!(rows.len(),1);assert_eq!(rows[0].close,1.0805);
 }
 #[tokio::test]
 async fn rejects_live_or_non_read_only_envelopes(){
  let data=CTraderMarketData::new(Duration::from_secs(30));
  let mut e=envelope("market.quote",serde_json::json!({"timestamp_ms":1_800_000_000_000,"bid":"1.0"}));
  e.environment="live".into();
  assert!(data.ingest(e,1_800_000_000_010).await.is_err());
  let mut e=envelope("market.quote",serde_json::json!({"timestamp_ms":1_800_000_000_000,"bid":"1.0"}));
  e.read_only=false;
  assert!(data.ingest(e,1_800_000_000_010).await.is_err());
 }
 #[tokio::test]
 async fn rejects_account_switch_and_crossed_quotes(){
  let data=CTraderMarketData::new(Duration::from_secs(30));
  data.ingest(envelope("market.quote",serde_json::json!({"timestamp_ms":1_800_000_000_000,"bid":"1.081","ask":"1.080"})),1_800_000_000_010).await.unwrap_err();
  data.ingest(envelope("account.snapshot",serde_json::json!({})),1_800_000_000_010).await.unwrap();
  let mut other=envelope("account.snapshot",serde_json::json!({}));other.account_id="999".into();
  assert!(data.ingest(other,1_800_000_000_020).await.is_err());
 }
}
