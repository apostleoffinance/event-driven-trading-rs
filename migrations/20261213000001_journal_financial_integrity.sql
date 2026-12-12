-- Append-only Journal cash movements and versioned valuation metadata.
-- This ledger is separate from broker equity and never authorizes trading.

CREATE TABLE IF NOT EXISTS journal_cash_entries (
    id TEXT PRIMARY KEY,
    owner_id TEXT NOT NULL CHECK (length(trim(owner_id)) > 0),
    journal_account_id TEXT NOT NULL,
    entry_type TEXT NOT NULL CHECK (entry_type IN ('deposit','withdrawal','adjustment','reversal')),
    amount NUMERIC(38,18) NOT NULL CHECK (amount > 0),
    signed_amount NUMERIC(38,18) NOT NULL CHECK (signed_amount <> 0),
    currency TEXT NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    description TEXT,
    idempotency_key TEXT NOT NULL CHECK (length(trim(idempotency_key)) BETWEEN 8 AND 200),
    reverses_entry_id TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    FOREIGN KEY (owner_id,journal_account_id) REFERENCES journal_accounts(owner_id,id),
    FOREIGN KEY (owner_id,reverses_entry_id) REFERENCES journal_cash_entries(owner_id,id),
    UNIQUE (owner_id,journal_account_id,idempotency_key),
    UNIQUE (owner_id,reverses_entry_id),
    UNIQUE (owner_id,id)
);
CREATE INDEX IF NOT EXISTS idx_journal_cash_entries_account_time
    ON journal_cash_entries(owner_id,journal_account_id,created_at DESC);
CREATE OR REPLACE FUNCTION journal_cash_entries_immutable() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'journal cash entries are append-only; append a reversal instead';
END;
$$ LANGUAGE plpgsql;
DROP TRIGGER IF EXISTS journal_cash_entries_no_update_delete ON journal_cash_entries;
CREATE TRIGGER journal_cash_entries_no_update_delete
    BEFORE UPDATE OR DELETE ON journal_cash_entries
    FOR EACH ROW EXECUTE FUNCTION journal_cash_entries_immutable();
DROP TRIGGER IF EXISTS journal_cash_entries_no_truncate ON journal_cash_entries;
CREATE TRIGGER journal_cash_entries_no_truncate
    BEFORE TRUNCATE ON journal_cash_entries
    FOR EACH STATEMENT EXECUTE FUNCTION journal_cash_entries_immutable();

CREATE TABLE IF NOT EXISTS journal_instrument_specs (
    id BIGSERIAL PRIMARY KEY,
    symbol TEXT NOT NULL,
    asset_class TEXT NOT NULL CHECK (asset_class IN ('forex','metal','crypto_spot','crypto_perpetual','index_cfd','other')),
    version INTEGER NOT NULL CHECK (version > 0),
    quantity_unit TEXT NOT NULL,
    contract_multiplier NUMERIC(38,18) NOT NULL CHECK (contract_multiplier > 0),
    base_currency TEXT,
    quote_currency TEXT NOT NULL CHECK (quote_currency ~ '^[A-Z]{3}$'),
    valuation_formula TEXT NOT NULL CHECK (valuation_formula IN ('quantity_times_price_times_multiplier')),
    active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(symbol,version)
);
CREATE UNIQUE INDEX IF NOT EXISTS uq_journal_instrument_specs_active
    ON journal_instrument_specs(symbol) WHERE active=TRUE;
