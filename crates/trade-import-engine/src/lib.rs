//! Deterministic historical trade import engine: readers, report detection,
//! canonical import contracts, adapter registry and the first MT5 XLSX adapter.
#![forbid(unsafe_code)]

use calamine::{open_workbook_auto_from_rs, Data, Reader};
use chrono::NaiveDateTime;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, io::Cursor, str::FromStr};
use zip::ZipArchive;

pub const MAX_UPLOAD_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_UNCOMPRESSED_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_ZIP_ENTRIES: usize = 256;
pub const MT5_PROFILE: &str = "mt5_ten_trade_history_v1";
pub const NORMALIZER_VERSION: &str = "edgenest_canonical_v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum TradingPlatform { Mt5, Mt4, CTrader }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum ImportFormat { Xlsx, Csv, Html }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Severity { Info, Warning, Error }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Direction { Long, Short }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum TradeStatus { Open, Closed }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum ExecutionKind { Entry, Exit }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceTimestamp {
    pub raw: String,
    pub local: Option<NaiveDateTime>,
    pub timezone: Option<String>,
    /// Never populated for MT5 server timestamps until the broker offset is known.
    pub utc: Option<chrono::DateTime<chrono::Utc>>,
}
impl SourceTimestamp {
    fn mt5(raw: &str) -> Self {
        let raw = raw.trim().to_owned();
        let local = NaiveDateTime::parse_from_str(&raw,"%Y.%m.%d %H:%M:%S").ok()
            .or_else(||NaiveDateTime::parse_from_str(&raw,"%Y-%m-%d %H:%M:%S").ok());
        Self { raw, local, timezone: None, utc: None }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AccountMetadata {
    pub account_number: Option<String>,
    pub currency: Option<String>,
    pub broker_server: Option<String>,
    pub environment: Option<String>,
    pub margin_mode: Option<String>,
    pub account_name: Option<String>,
    pub company: Option<String>,
    pub report_date: Option<SourceTimestamp>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationIssue {
    pub severity: Severity,
    pub code: String,
    pub message: String,
    pub section: Option<String>,
    pub row: Option<usize>,
    pub source_id: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanonicalTrade {
    pub source_system: String,
    pub source_trade_id: String,
    pub source_position_id: String,
    pub source_deal_ids: Vec<String>,
    pub source_order_ids: Vec<String>,
    pub symbol: String,
    pub raw_symbol: String,
    pub direction: Direction,
    pub status: TradeStatus,
    pub opened_at: SourceTimestamp,
    pub closed_at: Option<SourceTimestamp>,
    pub quantity: Decimal,
    pub entry_price: Decimal,
    pub exit_price: Option<Decimal>,
    pub stop_loss: Option<Decimal>,
    pub take_profit: Option<Decimal>,
    pub gross_pnl: Option<Decimal>,
    pub commission: Option<Decimal>,
    pub swap: Option<Decimal>,
    pub other_fees: Option<Decimal>,
    pub net_pnl: Option<Decimal>,
    pub pnl_currency: Option<String>,
    pub source_payload: Value,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanonicalExecution {
    pub source_system: String,
    pub source_execution_id: String,
    pub source_deal_id: String,
    pub source_order_id: Option<String>,
    pub source_position_id: Option<String>,
    pub symbol: String,
    pub kind: ExecutionKind,
    pub side: Direction,
    pub executed_at: SourceTimestamp,
    pub quantity: Decimal,
    pub price: Decimal,
    pub commission: Option<Decimal>,
    pub fee: Option<Decimal>,
    pub swap: Option<Decimal>,
    pub realized_pnl: Option<Decimal>,
    pub source_payload: Value,
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReportTotals {
    pub balance: Option<Decimal>,
    pub equity: Option<Decimal>,
    pub credit: Option<Decimal>,
    pub floating_pnl: Option<Decimal>,
    pub total_net_profit: Option<Decimal>,
    pub gross_profit: Option<Decimal>,
    pub gross_loss: Option<Decimal>,
    pub total_trades: Option<u64>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportPreview {
    pub platform: TradingPlatform,
    pub report_profile: String,
    pub normalizer_version: String,
    pub source_file_name: Option<String>,
    pub source_file_sha256: String,
    pub account: AccountMetadata,
    pub totals: ReportTotals,
    pub trades: Vec<CanonicalTrade>,
    pub executions: Vec<CanonicalExecution>,
    pub issues: Vec<ValidationIssue>,
}
#[derive(Debug, Clone)]
pub struct ReportDocument {
    pub format: ImportFormat,
    pub file_name: Option<String>,
    pub sha256: String,
    pub sheets: Vec<(String, Vec<Vec<String>>)>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detection {
    pub platform: Option<TradingPlatform>,
    pub profile: Option<String>,
    pub confidence: u8,
    pub matched_sections: Vec<String>,
}
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("file exceeds 10 MiB")]
    FileTooLarge,
    #[error("unsupported file format")]
    UnsupportedFormat,
    #[error("malformed import file: {0}")]
    Malformed(String),
    #[error("unsupported report profile: {0}")]
    UnsupportedProfile(String),
    #[error("no adapter recognizes this report")]
    NoAdapter,
    #[error("multiple adapters recognize this report")]
    AmbiguousAdapter,
}

pub trait TradeImportAdapter: Send + Sync {
    fn platform(&self) -> TradingPlatform;
    fn detect(&self, document: &ReportDocument) -> Detection;
    fn extract(&self, document: &ReportDocument) -> Result<ImportPreview,ImportError>;
}
#[derive(Default)]
pub struct AdapterRegistry { adapters: Vec<Box<dyn TradeImportAdapter>> }
impl AdapterRegistry {
    pub fn new() -> Self { Self::default() }
    pub fn register<A:TradeImportAdapter+'static>(&mut self,a:A) { self.adapters.push(Box::new(a)); }
    pub fn detect(&self,d:&ReportDocument)->Result<Detection,ImportError> {
        let found=self.adapters.iter().map(|a|a.detect(d)).filter(|x|x.platform.is_some()).collect::<Vec<_>>();
        match found.len(){0=>Err(ImportError::NoAdapter),1=>Ok(found[0].clone()),_=>Err(ImportError::AmbiguousAdapter)}
    }
    pub fn extract(&self,d:&ReportDocument)->Result<ImportPreview,ImportError>{
        let detected=self.detect(d)?; let p=detected.platform.ok_or(ImportError::NoAdapter)?;
        self.adapters.iter().find(|a|a.platform()==p&&a.detect(d).platform.is_some()).ok_or(ImportError::NoAdapter)?.extract(d)
    }
}
#[derive(Debug,Clone,Copy,Default)]
pub struct Mt5TradeHistoryAdapter;
impl TradeImportAdapter for Mt5TradeHistoryAdapter {
    fn platform(&self)->TradingPlatform{TradingPlatform::Mt5}
    fn detect(&self,d:&ReportDocument)->Detection{detect_report(d)}
    fn extract(&self,d:&ReportDocument)->Result<ImportPreview,ImportError>{extract_mt5(d)}
}

pub fn read_document(bytes:&[u8],file_name:Option<&str>)->Result<ReportDocument,ImportError>{
    if bytes.is_empty(){return Err(ImportError::Malformed("empty file".into()));}
    if bytes.len()>MAX_UPLOAD_BYTES{return Err(ImportError::FileTooLarge);}
    let mut h=Sha256::new();h.update(bytes);let sha256=h.finalize().iter().map(|b|format!("{b:02x}")).collect();
    let name=file_name.unwrap_or("").to_ascii_lowercase();
    let format=if bytes.starts_with(b"PK\x03\x04"){ImportFormat::Xlsx}
        else if name.ends_with(".xlsx"){return Err(ImportError::Malformed("XLSX extension without ZIP workbook signature".into()));}
        else if name.ends_with(".html")||name.ends_with(".htm")||looks_html(bytes){ImportFormat::Html}
        else if name.ends_with(".csv")||looks_csv(bytes){ImportFormat::Csv}
        else{return Err(ImportError::UnsupportedFormat)};
    let sheets=match format{
        ImportFormat::Xlsx=>read_xlsx(bytes)?,
        ImportFormat::Csv=>vec![("CSV".into(),parse_csv(std::str::from_utf8(bytes).map_err(|_|ImportError::Malformed("CSV must be UTF-8".into()))?)?)],
        ImportFormat::Html=>vec![("HTML".into(),parse_html(std::str::from_utf8(bytes).map_err(|_|ImportError::Malformed("HTML must be UTF-8".into()))?)?)],
    };
    Ok(ReportDocument{format,file_name:file_name.map(str::to_owned),sha256,sheets})
}
fn looks_html(b:&[u8])->bool{String::from_utf8_lossy(&b[..b.len().min(256)]).to_ascii_lowercase().contains("<table")}
fn looks_csv(b:&[u8])->bool{let s=String::from_utf8_lossy(&b[..b.len().min(256)]);s.contains(',')&&(s.contains('\n')||s.contains('\r'))}
fn read_xlsx(bytes:&[u8])->Result<Vec<(String,Vec<Vec<String>>)>,ImportError>{
    let mut zip=ZipArchive::new(Cursor::new(bytes)).map_err(|e|ImportError::Malformed(e.to_string()))?;
    if zip.len()==0||zip.len()>MAX_ZIP_ENTRIES{return Err(ImportError::Malformed("invalid XLSX ZIP entry count".into()));}
    let mut total=0u64;
    for i in 0..zip.len(){let f=zip.by_index(i).map_err(|e|ImportError::Malformed(e.to_string()))?;total=total.saturating_add(f.size());if total>MAX_UNCOMPRESSED_BYTES{return Err(ImportError::Malformed("XLSX expands beyond 64 MiB".into()));}}
    let mut wb=open_workbook_auto_from_rs(Cursor::new(bytes.to_vec())).map_err(|e|ImportError::Malformed(e.to_string()))?;
    let names=wb.sheet_names().to_owned();if names.is_empty()||names.len()>20{return Err(ImportError::Malformed("workbook must have 1–20 sheets".into()));}
    let mut out=Vec::new();
    for name in names{let range=wb.worksheet_range(&name).map_err(|e|ImportError::Malformed(e.to_string()))?;
        if range.height()>100_000||range.width()>128{return Err(ImportError::Malformed("worksheet exceeds 100,000 rows or 128 columns".into()));}
        out.push((name,range.rows().map(|r|r.iter().map(cell_text).collect()).collect()));
    } Ok(out)
}
fn cell_text(v:&Data)->String{match v{Data::Empty=>String::new(),Data::String(s)=>s.trim().into(),Data::Int(n)=>n.to_string(),Data::Float(n)=>n.to_string(),Data::Bool(b)=>b.to_string(),Data::DateTime(d)=>d.to_string(),Data::DateTimeIso(s)|Data::DurationIso(s)=>s.clone(),Data::Error(e)=>format!("#ERROR:{e:?}")}}
pub fn parse_csv(s:&str)->Result<Vec<Vec<String>>,ImportError>{
    let mut out=Vec::new();let(mut row,mut cell,mut q,mut after)=(Vec::new(),String::new(),false,false);let mut it=s.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c)=it.next(){if q{match c{'"' if it.peek()==Some(&'"')=>{it.next();cell.push('"')},'"'=>{q=false;after=true},_=>cell.push(c)}}else{match c{'"' if cell.is_empty()&&!after=>q=true,'"'=>return Err(ImportError::Malformed("quote inside unquoted CSV field".into())),','=>{row.push(std::mem::take(&mut cell));after=false},'\r'|'\n'=>{if c=='\r'&&it.peek()==Some(&'\n'){it.next();}row.push(std::mem::take(&mut cell));if row.iter().any(|x|!x.trim().is_empty()){out.push(std::mem::take(&mut row));}else{row.clear();}after=false},x if after&& !x.is_whitespace()=>return Err(ImportError::Malformed("characters after closing CSV quote".into())),_=>if !after{cell.push(c)}}}}
    if q{return Err(ImportError::Malformed("unterminated CSV quote".into()));}row.push(cell);if row.iter().any(|x|!x.trim().is_empty()){out.push(row);}Ok(out)
}
pub fn parse_html(s:&str)->Result<Vec<Vec<String>>,ImportError>{
    if !s.to_ascii_lowercase().contains("<table"){return Err(ImportError::Malformed("HTML table not found".into()));}
    let mut out=Vec::new();let(mut row,mut cell,mut in_row,mut in_cell)=(Vec::new(),String::new(),false,false);let mut it=s.chars().peekable();
    while let Some(c)=it.next(){if c=='<'{let mut tag=String::new();for x in it.by_ref(){if x=='>'{break;}tag.push(x);}let t=tag.trim().to_ascii_lowercase();let close=t.starts_with('/');let name=t.trim_start_matches('/').split_whitespace().next().unwrap_or("");
        match(name,close){("tr",false)=>{in_row=true;row.clear()},("tr",true)=>{if !row.is_empty(){out.push(std::mem::take(&mut row));}in_row=false},("td",false)|("th",false) if in_row=>{in_cell=true;cell.clear()},("td",true)|("th",true) if in_cell=>{row.push(cell.replace("&nbsp;"," ").replace("&amp;","&").replace("&lt;","<").replace("&gt;",">").split_whitespace().collect::<Vec<_>>().join(" "));cell.clear();in_cell=false},("br",_) if in_cell=>cell.push(' '),_=>{}}
    }else if in_cell{cell.push(c)}}
    if out.is_empty(){Err(ImportError::Malformed("HTML contains no table rows".into()))}else{Ok(out)}
}
fn n(s:&str)->String{s.trim().to_ascii_lowercase().replace(':',"").split_whitespace().collect::<Vec<_>>().join(" ")}
pub fn detect_report(d:&ReportDocument)->Detection{
    let mut matched=Vec::new();for(_,rows)in &d.sheets{
        let title=rows.iter().take(12).flatten().any(|v|n(v)=="trade history report");
        let has=|name:&str|rows.iter().any(|r|r.first().is_some_and(|v|n(v)==name));
        if title&&has("positions")&&has("orders")&&has("deals"){matched=vec!["trade_history_report".into(),"positions".into(),"orders".into(),"deals".into()];}
    }
    let ok=!matched.is_empty();Detection{platform:if ok{Some(TradingPlatform::Mt5)}else{None},profile:if ok{Some(MT5_PROFILE.into())}else{None},confidence:if ok{100}else{0},matched_sections:matched}
}
fn dec(s:&str)->Option<Decimal>{let x=s.trim().replace(',',"");if x.is_empty()||x=="-"{None}else{Decimal::from_str(&x).ok()}}
fn dt(s:&str)->SourceTimestamp{SourceTimestamp::mt5(s)}
fn issue(issues:&mut Vec<ValidationIssue>,code:&str,msg:String,section:&str,row:Option<usize>,id:Option<String>){issues.push(ValidationIssue{severity:Severity::Warning,code:code.into(),message:msg,section:Some(section.into()),row,source_id:id});}
fn extract_mt5(d:&ReportDocument)->Result<ImportPreview,ImportError>{
    if d.format!=ImportFormat::Xlsx{return Err(ImportError::UnsupportedProfile("MT5 Trade History adapter currently requires XLSX".into()));}
    let rows=d.sheets.iter().find(|(_,r)|r.iter().any(|x|x.first().is_some_and(|v|n(v)=="positions"))).map(|x|&x.1).ok_or_else(||ImportError::Malformed("Positions section missing".into()))?;
    let section=|name:&str|->Result<(usize,Vec<String>,Vec<(usize,Vec<String>)>),ImportError>{
        let start=rows.iter().position(|r|r.first().is_some_and(|v|n(v)==name)).ok_or_else(||ImportError::Malformed(format!("{name} section missing")))?;
        let header=rows.get(start+1).ok_or_else(||ImportError::Malformed(format!("{name} header missing")))?.clone();
        let end=rows.iter().enumerate().skip(start+1).find(|(_,r)|r.first().is_some_and(|v|["positions","orders","deals","results"].contains(&n(v).as_str()))).map(|x|x.0).unwrap_or(rows.len());
        let data=rows.iter().enumerate().take(end).skip(start+2).filter(|(_,r)|r.iter().any(|v|!v.trim().is_empty())).map(|(i,r)|(i+1,r.clone())).collect();
        Ok((start+1,header,data))
    };
    let(_,ph,pr)=section("positions")?;let(_,oh,orows)=section("orders")?;let(_,dh,drows)=section("deals")?;
    let expected=["time","position","symbol","type","volume","price","s / l","t / p","time","price","commission","swap","profit"];
    if ph.len()<13||!expected.iter().enumerate().all(|(i,v)|n(ph.get(i).map(String::as_str).unwrap_or(""))==*v){return Err(ImportError::UnsupportedProfile("unsupported MT5 Positions header layout".into()));}
    let mut account=AccountMetadata::default();
    for r in rows.iter().take(8){let label=r.first().map(|x|n(x)).unwrap_or_default();let v=r.get(3).cloned().unwrap_or_default();match label.as_str(){
        "name"=>account.account_name=Some(v),"company"=>account.company=Some(v),"date"=>account.report_date=Some(dt(&v)),
        "account"=>{if let Some((id,rest))=v.split_once('('){account.account_number=Some(id.trim().into());let parts=rest.trim_end_matches(')').split(',').map(str::trim).collect::<Vec<_>>();if let Some(c)=parts.first(){if c.len()==3{account.currency=Some(c.to_ascii_uppercase())}}if parts.len()>1{account.broker_server=Some(parts[1].into())}if parts.len()>2{account.environment=Some(parts[2].into())}if parts.len()>3{account.margin_mode=Some(parts[3].into())}}},_=>{}}}
    let mut positions:Vec<CanonicalTrade>=Vec::new();let mut p_entry:HashMap<String,Decimal>=HashMap::new();let mut p_exit:HashMap<String,Decimal>=HashMap::new();let mut fees:HashMap<String,Decimal>=HashMap::new();let mut fee_complete:HashMap<String,bool>=HashMap::new();let mut issues=Vec::new();
    for(rowno,r)in pr{if r.len()<13||r[1].trim().is_empty(){continue}let id=r[1].trim().to_owned();let side=match r[3].to_ascii_lowercase().as_str(){"buy"=>Direction::Long,"sell"=>Direction::Short,_=>return Err(ImportError::Malformed(format!("invalid Positions.Type at row {rowno}")))};let volume=dec(&r[4]).ok_or_else(||ImportError::Malformed(format!("invalid volume at Positions row {rowno}")))?;let entry=dec(&r[5]).ok_or_else(||ImportError::Malformed(format!("invalid entry price at Positions row {rowno}")))?;let closed=if r[8].trim().is_empty()||r[8].trim()=="-"{None}else{Some(dt(&r[8]))};let is_closed=closed.is_some();let commission=dec(&r[10]);let swap=dec(&r[11]);let gross=dec(&r[12]);let exit=dec(&r[9]);
        positions.push(CanonicalTrade{source_system:"mt5".into(),source_trade_id:id.clone(),source_position_id:id.clone(),source_deal_ids:vec![],source_order_ids:vec![],symbol:r[2].trim().to_ascii_uppercase(),raw_symbol:r[2].trim().into(),direction:side,status:if closed.is_some(){TradeStatus::Closed}else{TradeStatus::Open},opened_at:dt(&r[0]),closed_at:closed,quantity:volume,entry_price:entry,exit_price:exit,stop_loss:dec(&r[6]),take_profit:dec(&r[7]),gross_pnl:if is_closed{gross}else{None},commission,swap,other_fees:None,net_pnl:None,pnl_currency:account.currency.clone(),source_payload:json!({"positions_row":r,"profile":MT5_PROFILE})});
        p_entry.insert(id.clone(),Decimal::ZERO);p_exit.insert(id.clone(),Decimal::ZERO);fees.insert(id.clone(),Decimal::ZERO);fee_complete.insert(id,true);
    }
    let mut order_map:HashMap<String,Vec<String>>=HashMap::new();
    for(_,r)in orows{if r.len()>1&&!r[1].trim().is_empty(){order_map.insert(r[1].trim().into(),r);}}
    let mut executions=Vec::new();
    for(rowno,r)in drows{if r.len()<13||r[1].trim().is_empty(){continue}let typ=r[3].trim().to_ascii_lowercase();if typ!="buy"&&typ!="sell"{continue}let dir=r[4].trim().to_ascii_lowercase();if dir!="in"&&dir!="out"&&dir!="out by"{issue(&mut issues,"unsupported_deal_direction",format!("deal {} direction '{dir}' not normalized",r[1]),"Deals",Some(rowno),Some(r[1].clone()));continue}
        let kind=if dir=="in"{ExecutionKind::Entry}else{ExecutionKind::Exit};let side=if typ=="buy"{Direction::Long}else{Direction::Short};let qty=dec(&r[5]).ok_or_else(||ImportError::Malformed(format!("invalid Deals.Volume at row {rowno}")))?;let price=dec(&r[6]).ok_or_else(||ImportError::Malformed(format!("invalid Deals.Price at row {rowno}")))?;let order=r.get(7).filter(|x|!x.trim().is_empty()).cloned();let time=dt(&r[0]);let mut link:Option<usize>=None;
        if kind==ExecutionKind::Entry{if let Some(o)=&order{link=positions.iter().position(|p|p.source_position_id==*o)}if link.is_none(){let c=positions.iter().enumerate().filter(|(_,p)|p.symbol==r[2].trim().to_ascii_uppercase()&&p.direction==side&&p.opened_at.raw==time.raw&&p.quantity==qty).map(|(i,_)|i).collect::<Vec<_>>();if c.len()==1{link=Some(c[0])}}}
        else{let c=positions.iter().enumerate().filter(|(_,p)|p.symbol==r[2].trim().to_ascii_uppercase()&&p.direction!=side&&p.opened_at.local.is_some_and(|opened|time.local.is_some_and(|at|opened<=at))&&p.closed_at.as_ref().and_then(|x|x.local).is_some_and(|closed|time.local.is_some_and(|at|at<=closed))&&p.quantity-p_exit.get(&p.source_position_id).copied().unwrap_or_default()>=qty).map(|(i,_)|i).collect::<Vec<_>>();let exact=c.iter().copied().filter(|i|positions[*i].closed_at.as_ref().and_then(|x|x.local)==time.local).collect::<Vec<_>>();let chosen=if exact.len()==1{exact}else{c};if chosen.len()==1{link=Some(chosen[0])}else if chosen.len()>1{issue(&mut issues,"ambiguous_deal_position_link",format!("deal {} matches multiple positions; no ID guessed",r[1]),"Deals",Some(rowno),Some(r[1].clone()))}}
        let pid=link.map(|i|positions[i].source_position_id.clone());if let Some(i)=link{let id=positions[i].source_position_id.clone();positions[i].source_deal_ids.push(r[1].trim().into());if let Some(o)=&order{positions[i].source_order_ids.push(o.trim().into());}if kind==ExecutionKind::Entry{*p_entry.entry(id.clone()).or_default()+=qty}else{*p_exit.entry(id.clone()).or_default()+=qty}if let Some(fee)=dec(&r[9]){*fees.entry(id.clone()).or_default()+=fee}else{fee_complete.insert(id,false);}}else{issue(&mut issues,"unlinked_source_deal",format!("deal {} could not be assigned to one position",r[1]),"Deals",Some(rowno),Some(r[1].clone()))}
        executions.push(CanonicalExecution{source_system:"mt5".into(),source_execution_id:r[1].trim().into(),source_deal_id:r[1].trim().into(),source_order_id:order.clone(),source_position_id:pid,symbol:r[2].trim().into(),kind,side,executed_at:time,quantity:qty,price,commission:dec(&r[8]),fee:dec(&r[9]),swap:dec(&r[10]),realized_pnl:if kind==ExecutionKind::Exit{dec(&r[11])}else{None},source_payload:json!({"deal_row":r,"order_row":order.as_ref().and_then(|o|order_map.get(o))})});
    }
    for p in &mut positions{let id=p.source_position_id.clone();let complete=fee_complete.get(&id).copied().unwrap_or(false)&&p_entry.get(&id).copied().unwrap_or_default()==p.quantity&&(p.status==TradeStatus::Open||p_exit.get(&id).copied().unwrap_or_default()==p.quantity);if complete{p.other_fees=Some(fees.get(&id).copied().unwrap_or_default());}if p.status==TradeStatus::Closed{if let(Some(g),Some(c),Some(s),Some(f))=(p.gross_pnl,p.commission,p.swap,p.other_fees){p.net_pnl=Some(g+c+s+f)}}if p.opened_at.utc.is_none(){issue(&mut issues,"server_timezone_unconfirmed",format!("{} timestamps retained as server wall time; UTC offset not guessed",id),"Positions",None,Some(id.clone()))}if p.status==TradeStatus::Closed&&p_exit.get(&id).copied().unwrap_or_default()!=p.quantity{issue(&mut issues,"position_exit_volume_mismatch",format!("position {id} linked exit volume differs from source volume"),"Positions",None,Some(id))}}
    let mut totals=ReportTotals::default();for r in rows{let label=r.first().map(|x|n(x)).unwrap_or_default();let val=r.get(3).map(String::as_str).unwrap_or("");match label.as_str(){"balance"=>totals.balance=dec(val),"equity"=>totals.equity=dec(val),"credit facility"=>totals.credit=dec(val),"floating p/l"=>totals.floating_pnl=dec(val),"total net profit"=>totals.total_net_profit=dec(val),"total trades"=>totals.total_trades=dec(val).and_then(|x|x.to_string().parse().ok()),_=>{}}if n(r.get(4).map(String::as_str).unwrap_or(""))=="gross profit"{totals.gross_profit=r.get(7).and_then(|x|dec(x))}if n(r.get(8).map(String::as_str).unwrap_or(""))=="gross loss"{totals.gross_loss=r.get(11).and_then(|x|dec(x))}}
    if let Some(reported)=totals.total_net_profit{if positions.iter().all(|p|p.status==TradeStatus::Open||p.net_pnl.is_some()){let sum:Decimal=positions.iter().filter_map(|p|p.net_pnl).sum();if(sum-reported).abs()>Decimal::new(1,2){issue(&mut issues,"account_net_profit_mismatch",format!("position net P&L {sum} differs from report total {reported}"),"Results",None,None)}}}
    Ok(ImportPreview{platform:TradingPlatform::Mt5,report_profile:MT5_PROFILE.into(),normalizer_version:NORMALIZER_VERSION.into(),source_file_name:d.file_name.clone(),source_file_sha256:d.sha256.clone(),account,totals,trades:positions,executions,issues})
}
pub fn default_registry()->AdapterRegistry{let mut r=AdapterRegistry::new();r.register(Mt5TradeHistoryAdapter);r}
pub fn import_report(bytes:&[u8],name:Option<&str>)->Result<ImportPreview,ImportError>{let d=read_document(bytes,name)?;default_registry().extract(&d)}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn csv_handles_quotes(){let r=parse_csv("a,b\n1,\"two, three\"\n").unwrap();assert_eq!(r[1][1],"two, three");}
    #[test]fn csv_rejects_open_quote(){assert!(parse_csv("a,b\n1,\"x").is_err());}
    #[test]fn html_reads_table(){let r=parse_html("<table><tr><th>a</th></tr><tr><td>EURUSD</td></tr></table>").unwrap();assert_eq!(r[1][0],"EURUSD");}
    #[test]fn mt5_time_does_not_assume_utc(){let t=SourceTimestamp::mt5("2026.12.11 10:00:00");assert!(t.local.is_some());assert!(t.utc.is_none());}
}