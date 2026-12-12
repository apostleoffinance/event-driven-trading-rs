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
    CHECK ((entry_type='reversal') = (reverses_entry_id IS NOT NULL)),
    CHECK (
        (entry_type='deposit' AND signed_amount=amount) OR
        (entry_type='withdrawal' AND signed_amount=-amount) OR
        (entry_type IN ('adjustment','reversal') AND ABS(signed_amount)=amount)
    ),
    UNIQUE (owner_id,journal_account_id,idempotency_key),
    UNIQUE (owner_id,reverses_entry_id),
    UNIQUE (owner_id,id)
);
CREATE INDEX IF NOT EXISTS idx_journal_cash_entries_account_time
    ON journal_cash_entries(owner_id,journal_account_id,created_at DESC);
CREATE OR REPLACE FUNCTION journal_cash_entries_account_guard() RETURNS trigger AS $$
DECLARE
    account_currency TEXT;
    account_archived BOOLEAN;
BEGIN
    SELECT currency, archived INTO account_currency, account_archived
      FROM journal_accounts
     WHERE owner_id=NEW.owner_id AND id=NEW.journal_account_id
     FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'Journal account not found for cash entry';
    END IF;
    IF account_archived THEN
        RAISE EXCEPTION 'archived Journal accounts are read-only';
    END IF;
    IF account_currency <> NEW.currency THEN
        RAISE EXCEPTION 'cash entry currency must match Journal account currency';
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;
DROP TRIGGER IF EXISTS journal_cash_entries_account_guard ON journal_cash_entries;
CREATE TRIGGER journal_cash_entries_account_guard
    BEFORE INSERT ON journal_cash_entries
    FOR EACH ROW EXECUTE FUNCTION journal_cash_entries_account_guard();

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
    symbol TEXT NOT NULL CHECK (length(trim(symbol)) > 0),
    venue_key TEXT NOT NULL DEFAULT '*' CHECK (length(trim(venue_key)) > 0),
    asset_class TEXT NOT NULL CHECK (asset_class IN ('forex','metal','crypto_spot','crypto_perpetual','index_cfd','other')),
    version INTEGER NOT NULL CHECK (version > 0),
    quantity_unit TEXT NOT NULL CHECK (length(trim(quantity_unit)) > 0),
    contract_multiplier NUMERIC(38,18) NOT NULL CHECK (contract_multiplier > 0),
    base_currency TEXT CHECK (base_currency IS NULL OR length(trim(base_currency)) > 0),
    quote_currency TEXT NOT NULL CHECK (quote_currency ~ '^[A-Z]{3}$'),
    valuation_formula TEXT NOT NULL CHECK (valuation_formula IN ('quantity_times_price_times_multiplier')),
    active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(symbol,venue_key,version)
);
CREATE UNIQUE INDEX IF NOT EXISTS uq_journal_instrument_specs_active
    ON journal_instrument_specs(symbol,venue_key) WHERE active=TRUE;

-- Instrument metadata is versioned: only the active flag may change in place.
CREATE OR REPLACE FUNCTION journal_instrument_specs_version_guard() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'instrument specifications are versioned; insert a new version instead';
    END IF;
    IF NEW.symbol IS DISTINCT FROM OLD.symbol
       OR NEW.venue_key IS DISTINCT FROM OLD.venue_key
       OR NEW.asset_class IS DISTINCT FROM OLD.asset_class
       OR NEW.version IS DISTINCT FROM OLD.version
       OR NEW.quantity_unit IS DISTINCT FROM OLD.quantity_unit
       OR NEW.contract_multiplier IS DISTINCT FROM OLD.contract_multiplier
       OR NEW.base_currency IS DISTINCT FROM OLD.base_currency
       OR NEW.quote_currency IS DISTINCT FROM OLD.quote_currency
       OR NEW.valuation_formula IS DISTINCT FROM OLD.valuation_formula
       OR NEW.created_at IS DISTINCT FROM OLD.created_at THEN
        RAISE EXCEPTION 'instrument specification fields are immutable; insert a new version';
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

DROP TRIGGER IF EXISTS journal_instrument_specs_version_guard ON journal_instrument_specs;
CREATE TRIGGER journal_instrument_specs_version_guard
    BEFORE UPDATE OR DELETE ON journal_instrument_specs
    FOR EACH ROW EXECUTE FUNCTION journal_instrument_specs_version_guard();
DROP TRIGGER IF EXISTS journal_instrument_specs_no_truncate ON journal_instrument_specs;
CREATE TRIGGER journal_instrument_specs_no_truncate
    BEFORE TRUNCATE ON journal_instrument_specs
    FOR EACH STATEMENT EXECUTE FUNCTION journal_cash_entries_immutable();
