use axum::{extract::{Path, State}, http::{HeaderMap, StatusCode}, response::{IntoResponse, Response}, Json};
use chrono::Utc;
use rust_decimal::Decimal;
use serde::Deserialize;
use crate::{auth::Claims, AppState};

fn principal(state:&AppState,headers:&HeaderMap)->Result<Claims,Response>{
    state.auth.authenticate(headers).map_err(|error| error.into_response())
}
fn error(status:StatusCode,code:&str,message:&str)->Response{
    (status,Json(serde_json::json!({"error":{"code":code,"message":message}}))).into_response()
}
fn internal()->Response{error(StatusCode::INTERNAL_SERVER_ERROR,"internal_error","Internal server error")}
#[derive(Debug,Deserialize)]
pub struct CashEntryWrite {
    pub entry_type:String,
    pub amount:Decimal,
    pub direction:Option<String>,
    pub currency:String,
    pub description:Option<String>,
    pub idempotency_key:String,
}
#[derive(Debug,Deserialize)]
pub struct ReverseWrite { pub idempotency_key:String, pub description:Option<String> }

pub async fn list_cash_entries(State(state):State<AppState>,headers:HeaderMap,Path(account_id):Path<String>)->Response{
    let claims=match principal(&state,&headers){Ok(c)=>c,Err(e)=>return e};
    let rows=sqlx::query_as::<_,(String,String,Decimal,Decimal,String,Option<String>,String,Option<String>,chrono::DateTime<Utc>)>(
        "SELECT id,entry_type,amount,signed_amount,currency,description,idempotency_key,reverses_entry_id,created_at FROM journal_cash_entries WHERE owner_id=$1 AND journal_account_id=$2 ORDER BY created_at DESC,id DESC"
    ).bind(&claims.sub).bind(&account_id).fetch_all(state.store.pool()).await;
    match rows {
        Ok(rows)=>Json(serde_json::json!({"data":rows.into_iter().map(|(id,entry_type,amount,signed_amount,currency,description,idempotency_key,reverses_entry_id,created_at)|serde_json::json!({"id":id,"entry_type":entry_type,"amount":amount.to_string(),"signed_amount":signed_amount.to_string(),"currency":currency,"description":description,"idempotency_key":idempotency_key,"reverses_entry_id":reverses_entry_id,"created_at":created_at})).collect::<Vec<_>>()})).into_response(),
        Err(_)=>internal()
    }
}

pub async fn create_cash_entry(State(state):State<AppState>,headers:HeaderMap,Path(account_id):Path<String>,Json(input):Json<CashEntryWrite>)->Response{
    let claims=match principal(&state,&headers){Ok(c)=>c,Err(e)=>return e};
    let kind=input.entry_type.trim().to_ascii_lowercase();
    let currency=input.currency.trim().to_ascii_uppercase();
    let key=input.idempotency_key.trim();
    if !["deposit","withdrawal","adjustment"].contains(&kind.as_str()) || input.amount<=Decimal::ZERO ||
       currency.len()!=3 || !currency.chars().all(|c|c.is_ascii_uppercase()) || !(8..=200).contains(&key.len()) ||
       input.description.as_deref().is_some_and(|s|s.len()>1000) ||
       (kind=="adjustment" && !matches!(input.direction.as_deref(),Some("in"|"out"))) ||
       (kind!="adjustment" && input.direction.is_some()) {
        return error(StatusCode::BAD_REQUEST,"invalid_cash_entry","Provide a valid type, positive amount, account currency, idempotency key and adjustment direction.");
    }
    let signed=match kind.as_str(){"deposit"=>input.amount,"withdrawal"=>-input.amount,"adjustment"=>if input.direction.as_deref()==Some("in"){input.amount}else{-input.amount},_=>Decimal::ZERO};
    let mut tx=match state.store.pool().begin().await{Ok(tx)=>tx,Err(_)=>return internal()};
    let account=sqlx::query_as::<_,(String,bool)>("SELECT currency,archived FROM journal_accounts WHERE owner_id=$1 AND id=$2 FOR UPDATE")
        .bind(&claims.sub).bind(&account_id).fetch_optional(&mut *tx).await;
    let Some((account_currency,archived))=(match account{Ok(v)=>v,Err(_)=>return internal()}) else{return error(StatusCode::NOT_FOUND,"not_found","Journal account not found.")};
    if archived{return error(StatusCode::CONFLICT,"account_archived","Archived Journal accounts are read-only.")};
    if account_currency!=currency{return error(StatusCode::BAD_REQUEST,"currency_mismatch","Cash entries must use the Journal account currency.")};
    let id=uuid::Uuid::new_v4().to_string();
    let inserted=sqlx::query("INSERT INTO journal_cash_entries(id,owner_id,journal_account_id,entry_type,amount,signed_amount,currency,description,idempotency_key) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9) ON CONFLICT(owner_id,journal_account_id,idempotency_key) DO NOTHING")
        .bind(&id).bind(&claims.sub).bind(&account_id).bind(&kind).bind(input.amount).bind(signed).bind(&currency).bind(input.description.as_deref().map(str::trim)).bind(key)
        .execute(&mut *tx).await;
    match inserted {
        Ok(result) if result.rows_affected()==1=>{},
        Ok(_)=>{
            let existing=sqlx::query_as::<_,(String,String,Decimal,String)>("SELECT id,entry_type,signed_amount,currency FROM journal_cash_entries WHERE owner_id=$1 AND journal_account_id=$2 AND idempotency_key=$3")
                .bind(&claims.sub).bind(&account_id).bind(key).fetch_optional(&mut *tx).await;
            let _=tx.rollback().await;
            return match existing{Ok(Some((id,existing_kind,existing_amount,existing_currency))) if existing_kind==kind && existing_amount==signed && existing_currency==currency=>Json(serde_json::json!({"data":{"id":id,"already_recorded":true}})).into_response(),_=>error(StatusCode::CONFLICT,"idempotency_conflict","This idempotency key was already used for a different cash entry.")};
        },
        Err(_)=>return internal()
    }
    if tx.commit().await.is_err(){return internal()}
    (StatusCode::CREATED,Json(serde_json::json!({"data":{"id":id,"entry_type":kind,"amount":input.amount.to_string(),"signed_amount":signed.to_string(),"currency":currency}}))).into_response()
}

pub async fn reverse_cash_entry(State(state):State<AppState>,headers:HeaderMap,Path((account_id,entry_id)):Path<(String,String)>,Json(input):Json<ReverseWrite>)->Response{
    let claims=match principal(&state,&headers){Ok(c)=>c,Err(e)=>return e};
    let key=input.idempotency_key.trim();
    if !(8..=200).contains(&key.len()) || input.description.as_deref().is_some_and(|s|s.len()>1000){return error(StatusCode::BAD_REQUEST,"invalid_reversal","A valid idempotency key is required.")};
    let mut tx=match state.store.pool().begin().await{Ok(tx)=>tx,Err(_)=>return internal()};
    let original=sqlx::query_as::<_,(Decimal,String,String)>("SELECT signed_amount,currency,entry_type FROM journal_cash_entries WHERE owner_id=$1 AND journal_account_id=$2 AND id=$3 AND reverses_entry_id IS NULL FOR UPDATE")
        .bind(&claims.sub).bind(&account_id).bind(&entry_id).fetch_optional(&mut *tx).await;
    let Some((signed,currency,kind))=(match original{Ok(v)=>v,Err(_)=>return internal()}) else{return error(StatusCode::NOT_FOUND,"not_found","Original cash entry not found.")};
    if kind=="reversal"{return error(StatusCode::CONFLICT,"invalid_reversal","A reversal cannot itself be reversed.")};
    let account=sqlx::query_scalar::<_,bool>("SELECT NOT archived FROM journal_accounts WHERE owner_id=$1 AND id=$2 FOR UPDATE")
        .bind(&claims.sub).bind(&account_id).fetch_optional(&mut *tx).await;
    if !matches!(account,Ok(Some(true))){return error(StatusCode::CONFLICT,"account_archived","Cash ledger reversal requires an active Journal account.")};
    let id=uuid::Uuid::new_v4().to_string();
    let inserted=sqlx::query("INSERT INTO journal_cash_entries(id,owner_id,journal_account_id,entry_type,amount,signed_amount,currency,description,idempotency_key,reverses_entry_id) VALUES($1,$2,$3,'reversal',$4,$5,$6,$7,$8,$9) ON CONFLICT DO NOTHING")
        .bind(&id).bind(&claims.sub).bind(&account_id).bind(signed.abs()).bind(-signed).bind(&currency).bind(input.description.as_deref().map(str::trim)).bind(key).bind(&entry_id)
        .execute(&mut *tx).await;
    match inserted {
        Ok(result) if result.rows_affected()==1 => {},
        Ok(_) => {
            let replay=sqlx::query_as::<_,(String,Option<String>,Decimal)>("SELECT id,reverses_entry_id,signed_amount FROM journal_cash_entries WHERE owner_id=$1 AND journal_account_id=$2 AND idempotency_key=$3")
                .bind(&claims.sub).bind(&account_id).bind(key).fetch_optional(&mut *tx).await;
            let _=tx.rollback().await;
            return match replay {
                Ok(Some((existing_id,Some(reversed_id),existing_amount))) if reversed_id==entry_id && existing_amount == -signed =>
                    Json(serde_json::json!({"data":{"id":existing_id,"reverses_entry_id":reversed_id,"already_recorded":true}})).into_response(),
                Ok(Some(_)) => error(StatusCode::CONFLICT,"idempotency_conflict","This idempotency key was already used for a different cash entry."),
                Ok(None) => error(StatusCode::CONFLICT,"already_reversed","This cash entry already has a reversal."),
                Err(_) => internal(),
            };
        },
        Err(_) => return internal(),
    };
    if tx.commit().await.is_err(){return internal()}
    (StatusCode::CREATED,Json(serde_json::json!({"data":{"id":id,"reverses_entry_id":entry_id,"signed_amount":(-signed).to_string(),"currency":currency}}))).into_response()
}

/// Journal exposure endpoint deliberately fails closed until a trusted mark-price adapter is configured.
pub async fn exposure(State(state):State<AppState>,headers:HeaderMap)->Response{
    use crate::valuation::{aggregate,evaluate_with_providers,NoTrustedFxProvider,NoTrustedMarkProvider,OpenPosition};
    use chrono::Duration;
    let claims=match principal(&state,&headers){Ok(c)=>c,Err(e)=>return e};
    let rows=sqlx::query_as::<_,(String,String,String,String,String,Decimal)>(
        "SELECT t.id,t.journal_account_id,t.symbol,t.direction,COALESCE(NULLIF(a.broker,''),'*'),t.quantity FROM journal_trades t JOIN journal_accounts a ON a.owner_id=t.owner_id AND a.id=t.journal_account_id WHERE t.owner_id=$1 AND t.status='open' AND a.archived=FALSE AND a.linked_trading_account_id IS NULL ORDER BY t.opened_at"
    ).bind(&claims.sub).fetch_all(state.store.pool()).await;
    let rows=match rows{Ok(v)=>v,Err(_)=>return internal()};
    let mut values=Vec::new();
    let marks=NoTrustedMarkProvider;
    let fx_rates=NoTrustedFxProvider;
    for (id,account_id,symbol,direction,venue_key,quantity) in rows{
        let specrow=sqlx::query_as::<_,(i32,String,String,Decimal,Option<String>,String)>("SELECT version,asset_class,quantity_unit,contract_multiplier,base_currency,quote_currency FROM journal_instrument_specs WHERE symbol=$1 AND (lower(venue_key)=lower($2) OR venue_key='*') AND active=TRUE ORDER BY (lower(venue_key)=lower($2)) DESC LIMIT 1")
            .bind(&symbol).bind(&venue_key).fetch_optional(state.store.pool()).await;
        let spec=match specrow{Ok(Some((version,asset_class,quantity_unit,multiplier,base_currency,quote_currency)))=>Some(crate::valuation::InstrumentSpec{symbol:symbol.clone(),version,asset_class,quantity_unit,multiplier,base_currency,quote_currency}),Ok(None)=>None,Err(_)=>return internal()};
        let pos=OpenPosition{id,account_id,symbol,direction,quantity};
        values.push(evaluate_with_providers(&pos,spec.as_ref(),&marks,&fx_rates,"USD",Utc::now(),Duration::seconds(15)));
    }
    Json(serde_json::json!({"data":aggregate("USD",values)})).into_response()
}
