CREATE TABLE valuations (
    portfolio_id BIGINT UNSIGNED NOT NULL,
    snapshot_id BIGINT UNSIGNED NOT NULL,
    account_id BIGINT UNSIGNED NOT NULL,
    currency CHAR(3) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    balance DECIMAL(57, 28),
    invested_amount DECIMAL(57, 28),
    PRIMARY KEY (snapshot_id, account_id, currency),
    CONSTRAINT valuations_snapshot FOREIGN KEY (portfolio_id, snapshot_id)
        REFERENCES snapshots (portfolio_id, id) ON DELETE CASCADE,
    CONSTRAINT valuations_account FOREIGN KEY (portfolio_id, account_id)
        REFERENCES tracked_accounts (portfolio_id, id),
    CONSTRAINT valuations_currency CHECK (currency IN ('CZK', 'EUR', 'USD'))
) ENGINE = InnoDB DEFAULT CHARACTER SET = utf8mb4;
