CREATE TABLE cash_flows (
    portfolio_id BIGINT UNSIGNED NOT NULL,
    account_id BIGINT UNSIGNED NOT NULL,
    source_id VARCHAR(191) COLLATE utf8mb4_0900_bin NOT NULL,
    occurred_on DATE NOT NULL,
    effective_on DATE NOT NULL,
    boundary_known BOOLEAN NOT NULL,
    currency CHAR(3) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    amount DECIMAL(57, 28) NOT NULL,
    PRIMARY KEY (portfolio_id, source_id),
    KEY cash_flows_chronology (portfolio_id, effective_on, source_id),
    CONSTRAINT cash_flows_account FOREIGN KEY (portfolio_id, account_id)
        REFERENCES tracked_accounts (portfolio_id, id),
    CONSTRAINT cash_flows_currency CHECK (currency IN ('CZK', 'EUR', 'USD'))
) ENGINE = InnoDB DEFAULT CHARACTER SET utf8mb4;
