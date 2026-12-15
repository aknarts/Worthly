CREATE TABLE dividends (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    portfolio_id BIGINT UNSIGNED NOT NULL,
    account_id BIGINT UNSIGNED NOT NULL,
    source_id VARCHAR(191) COLLATE utf8mb4_0900_bin NOT NULL,
    paid_on DATE NOT NULL,
    ticker VARCHAR(64) NOT NULL,
    amount DECIMAL(57, 28) NOT NULL,
    currency CHAR(3) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    tax DECIMAL(57, 28),
    tax_currency CHAR(3) CHARACTER SET ascii COLLATE ascii_bin,
    PRIMARY KEY (id),
    UNIQUE KEY dividends_source (portfolio_id, account_id, source_id),
    KEY dividends_chronology (portfolio_id, paid_on DESC, id DESC),
    CONSTRAINT dividends_account FOREIGN KEY (portfolio_id, account_id)
        REFERENCES tracked_accounts (portfolio_id, id),
    CONSTRAINT dividends_tax_pair CHECK ((tax IS NULL) = (tax_currency IS NULL))
) ENGINE = InnoDB DEFAULT CHARACTER SET = utf8mb4;
