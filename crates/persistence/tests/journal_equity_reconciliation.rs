//! Equity reconciliation tests for the Journal cash ledger and trade currency handling.
use sqlx::PgPool;

#[sqlx::test(migrations = "../../migrations")]
async fn journal_equity_reconciles_cash_and_refuses_mixed_currency_pnl(pool: PgPool) {
    sqlx::query("INSERT INTO journal_accounts(id,owner_id,name,currency,initial_balance) VALUES ('equity-a','equity-owner','USD ledger','USD',1000)")
        .execute(&pool).await.expect("account insert");
    sqlx::query("INSERT INTO journal_trades(id,owner_id,journal_account_id,symbol,direction,status,source,opened_at,closed_at,quantity,entry_price,exit_price,net_pnl,pnl_currency) VALUES ('equity-usd','equity-owner','equity-a','EURUSD','long','closed','manual','2026-01-01T10:00:00Z','2026-01-01T11:00:00Z',1,1.1,1.2,200,'USD'),('equity-eur','equity-owner','equity-a','EURUSD','long','closed','manual','2026-01-02T10:00:00Z','2026-01-02T11:00:00Z',1,1.1,1.2,50,'EUR')")
        .execute(&pool).await.expect("closed trades insert");
    sqlx::query("INSERT INTO journal_cash_entries(id,owner_id,journal_account_id,entry_type,amount,signed_amount,currency,idempotency_key) VALUES ('equity-deposit','equity-owner','equity-a','deposit',500,500,'USD','equity-deposit-01'),('equity-withdrawal','equity-owner','equity-a','withdrawal',100,-100,'USD','equity-withdrawal-01')")
        .execute(&pool).await.expect("cash entries insert");

    let (initial,cash,pnl,unconverted):(rust_decimal::Decimal,rust_decimal::Decimal,rust_decimal::Decimal,i64)=sqlx::query_as(
        "SELECT a.initial_balance,COALESCE((SELECT SUM(signed_amount) FROM journal_cash_entries WHERE owner_id=a.owner_id AND journal_account_id=a.id),0),COALESCE(SUM(CASE WHEN t.status='closed' AND t.pnl_currency=a.currency THEN t.net_pnl ELSE 0 END),0),COUNT(t.id) FILTER (WHERE t.status='closed' AND (t.net_pnl IS NULL OR t.pnl_currency<>a.currency))::BIGINT FROM journal_accounts a LEFT JOIN journal_trades t ON t.owner_id=a.owner_id AND t.journal_account_id=a.id WHERE a.owner_id='equity-owner' AND a.id='equity-a' GROUP BY a.id"
    ).fetch_one(&pool).await.expect("equity reconciliation query");
    assert_eq!(initial + cash + pnl, rust_decimal::Decimal::from(1600));
    assert_eq!(unconverted, 1, "foreign-currency trade P&L must prevent a complete equity claim");
}
