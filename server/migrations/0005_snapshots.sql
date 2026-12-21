CREATE TABLE snapshots (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    portfolio_id BIGINT UNSIGNED NOT NULL,
    snapshot_date DATE NOT NULL,
    revision BIGINT UNSIGNED NOT NULL DEFAULT 1,
    PRIMARY KEY (id),
    UNIQUE KEY snapshots_portfolio_id (portfolio_id, id),
    UNIQUE KEY snapshots_portfolio_date (portfolio_id, snapshot_date),
    CONSTRAINT snapshots_portfolio FOREIGN KEY (portfolio_id) REFERENCES portfolios (id),
    CONSTRAINT snapshots_revision CHECK (revision > 0)
) ENGINE = InnoDB DEFAULT CHARACTER SET = utf8mb4;
