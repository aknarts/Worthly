CREATE TABLE earnings (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    portfolio_id BIGINT UNSIGNED NOT NULL,
    period DATE NOT NULL,
    currency CHAR(3) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    paid_on DATE NULL,
    amounts JSON NOT NULL,
    principal_estimated BOOLEAN NOT NULL DEFAULT FALSE,
    revision BIGINT UNSIGNED NOT NULL DEFAULT 1,
    PRIMARY KEY (id),
    UNIQUE KEY earnings_portfolio_period_currency (portfolio_id, period, currency),
    CONSTRAINT earnings_portfolio FOREIGN KEY (portfolio_id) REFERENCES portfolios (id),
    CONSTRAINT earnings_month CHECK (DAYOFMONTH(period) = 1),
    CONSTRAINT earnings_currency CHECK (currency IN ('CZK', 'EUR', 'USD')),
    CONSTRAINT earnings_revision CHECK (revision > 0)
) ENGINE = InnoDB DEFAULT CHARACTER SET = utf8mb4;
