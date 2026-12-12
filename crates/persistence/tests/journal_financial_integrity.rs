//! Integration coverage for the append-only Journal cash ledger and instrument registry.
use sqlx::PgPool;

#[sqlx::test(migrations = "../../migrations")]
async fn cash_movements_are_idempotent_owner_scoped_and_append_only(pool: PgPool) {
    sqlx::query("INSERT INTO journal_accounts(id,owner_id,name,currency) VALUES ('ledger-a','owner-a','Ledger A','USD'),('ledger-b','owner-b','Ledger B','USD')")
        .execute(&pool).await.expect("accounts insert");

    sqlx::query("INSERT INTO journal_cash_entries(id,owner_id,journal_account_id,entry_type,amount,signed_amount,currency,idempotency_key) VALUES ('deposit-1','owner-a','ledger-a','deposit',500,500,'USD','deposit-key-0001'),('withdraw-1','owner-a','ledger-a','withdrawal',125,-125,'USD','withdraw-key-001')")
        .execute(&pool).await.expect("cash movements insert");

    let net: rust_decimal::Decimal = sqlx::query_scalar("SELECT SUM(signed_amount) FROM journal_cash_entries WHERE owner_id='owner-a' AND journal_account_id='ledger-a'")
        .fetch_one(&pool).await.expect("ledger sum");
    assert_eq!(net, rust_decimal::Decimal::from(375));

    let duplicate_key = sqlx::query("INSERT INTO journal_cash_entries(id,owner_id,journal_account_id,entry_type,amount,signed_amount,currency,idempotency_key) VALUES ('duplicate','owner-a','ledger-a','deposit',500,500,'USD','deposit-key-0001')")
        .execute(&pool).await;
    assert!(duplicate_key.is_err(), "owner/account idempotency key must be unique");

    let cross_owner = sqlx::query("INSERT INTO journal_cash_entries(id,owner_id,journal_account_id,entry_type,amount,signed_amount,currency,idempotency_key) VALUES ('cross-owner','owner-b','ledger-a','deposit',1,1,'USD','cross-owner-key')")
        .execute(&pool).await;
    assert!(cross_owner.is_err(), "cash entries cannot reference another owner's account");

    sqlx::query("INSERT INTO journal_cash_entries(id,owner_id,journal_account_id,entry_type,amount,signed_amount,currency,idempotency_key,reverses_entry_id) VALUES ('reversal-1','owner-a','ledger-a','reversal',500,-500,'USD','reversal-key-0001','deposit-1')")
        .execute(&pool).await.expect("reversal append");

    let duplicate_reversal = sqlx::query("INSERT INTO journal_cash_entries(id,owner_id,journal_account_id,entry_type,amount,signed_amount,currency,idempotency_key,reverses_entry_id) VALUES ('reversal-2','owner-a','ledger-a','reversal',500,-500,'USD','reversal-key-0002','deposit-1')")
        .execute(&pool).await;
    assert!(duplicate_reversal.is_err(), "an entry can only be reversed once");

    let update = sqlx::query("UPDATE journal_cash_entries SET description='rewritten' WHERE id='deposit-1'")
        .execute(&pool).await;
    assert!(update.is_err(), "cash ledger rows cannot be updated");
    let delete = sqlx::query("DELETE FROM journal_cash_entries WHERE id='deposit-1'")
        .execute(&pool).await;
    assert!(delete.is_err(), "cash ledger rows cannot be deleted");

    // Reversals restore the original balance while preserving the full audit trail.
    let final_net: rust_decimal::Decimal = sqlx::query_scalar("SELECT SUM(signed_amount) FROM journal_cash_entries WHERE owner_id='owner-a' AND journal_account_id='ledger-a'")
        .fetch_one(&pool).await.expect("reconciled ledger sum");
    assert_eq!(final_net, rust_decimal::Decimal::from(-125));

    let wrong_currency = sqlx::query("INSERT INTO journal_cash_entries(id,owner_id,journal_account_id,entry_type,amount,signed_amount,currency,idempotency_key) VALUES ('wrong-currency','owner-a','ledger-a','deposit',1,1,'EUR','wrong-currency-key')")
        .execute(&pool).await;
    assert!(wrong_currency.is_err(), "cash movement currency must match the account");

    sqlx::query("UPDATE journal_accounts SET archived=TRUE WHERE id='ledger-a'")
        .execute(&pool).await.expect("account archive");
    let archived_write = sqlx::query("INSERT INTO journal_cash_entries(id,owner_id,journal_account_id,entry_type,amount,signed_amount,currency,idempotency_key) VALUES ('archived-write','owner-a','ledger-a','deposit',1,1,'USD','archived-write-key')")
        .execute(&pool).await;
    assert!(archived_write.is_err(), "archived Journal accounts must be read-only");
}

#[sqlx::test(migrations = "../../migrations")]
async fn instrument_specs_are_versioned_and_only_one_version_is_active(pool: PgPool) {
    sqlx::query("INSERT INTO journal_instrument_specs(symbol,asset_class,version,quantity_unit,contract_multiplier,quote_currency,valuation_formula,active) VALUES ('TESTFX','forex',1,'base_units',1,'USD','quantity_times_price_times_multiplier',FALSE),('TESTFX','forex',2,'base_units',1,'USD','quantity_times_price_times_multiplier',TRUE)")
        .execute(&pool).await.expect("instrument versions insert");
    // Broker-specific contract definitions can coexist for the same symbol.
    sqlx::query("INSERT INTO journal_instrument_specs(symbol,venue_key,asset_class,version,quantity_unit,contract_multiplier,quote_currency,valuation_formula,active) VALUES ('TESTFX','BrokerA','forex',1,'lots',100000,'USD','quantity_times_price_times_multiplier',TRUE)")
        .execute(&pool).await.expect("venue-specific instrument spec insert");

    let duplicate_active = sqlx::query("INSERT INTO journal_instrument_specs(symbol,asset_class,version,quantity_unit,contract_multiplier,quote_currency,valuation_formula,active) VALUES ('TESTFX','forex',3,'base_units',1,'USD','quantity_times_price_times_multiplier',TRUE)")
        .execute(&pool).await;
    assert!(duplicate_active.is_err(), "only one active specification per symbol is allowed");

    let mutate_contract = sqlx::query("UPDATE journal_instrument_specs SET contract_multiplier=10 WHERE symbol='TESTFX' AND version=2")
        .execute(&pool).await;
    assert!(mutate_contract.is_err(), "published instrument contract metadata is immutable");

    sqlx::query("UPDATE journal_instrument_specs SET active=FALSE WHERE symbol='TESTFX' AND version=2")
        .execute(&pool).await.expect("deactivating a specification is permitted");
    sqlx::query("INSERT INTO journal_instrument_specs(symbol,asset_class,version,quantity_unit,contract_multiplier,quote_currency,valuation_formula,active) VALUES ('TESTFX','forex',3,'base_units',1,'USD','quantity_times_price_times_multiplier',TRUE)")
        .execute(&pool).await.expect("new spec version can be activated");
}
