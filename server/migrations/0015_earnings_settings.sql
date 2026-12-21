CREATE TABLE earnings_settings (
    portfolio_id BIGINT UNSIGNED NOT NULL,
    assumptions JSON NOT NULL,
    revision BIGINT UNSIGNED NOT NULL DEFAULT 1,
    PRIMARY KEY (portfolio_id),
    CONSTRAINT earnings_settings_portfolio FOREIGN KEY (portfolio_id) REFERENCES portfolios (id),
    CONSTRAINT earnings_settings_revision CHECK (revision > 0)
) ENGINE = InnoDB DEFAULT CHARACTER SET = utf8mb4;
