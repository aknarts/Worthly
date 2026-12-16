CREATE TABLE dividend_source_links (
    portfolio_id BIGINT UNSIGNED NOT NULL,
    account_id BIGINT UNSIGNED NOT NULL,
    source_id VARCHAR(191) COLLATE utf8mb4_0900_bin NOT NULL,
    recorded_source_id VARCHAR(191) COLLATE utf8mb4_0900_bin NOT NULL,
    fingerprint BINARY(32) NOT NULL,
    PRIMARY KEY (portfolio_id, account_id, source_id),
    UNIQUE KEY dividend_source_links_recorded (portfolio_id, account_id, recorded_source_id),
    CONSTRAINT dividend_source_links_payment FOREIGN KEY (portfolio_id, account_id, recorded_source_id)
        REFERENCES dividends (portfolio_id, account_id, source_id) ON DELETE CASCADE
) ENGINE = InnoDB DEFAULT CHARACTER SET = utf8mb4;
