CREATE TABLE tracked_accounts (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    portfolio_id BIGINT UNSIGNED NOT NULL,
    name VARCHAR(191) COLLATE utf8mb4_0900_bin NOT NULL,
    asset_type VARCHAR(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    active BOOLEAN NOT NULL DEFAULT TRUE,
    PRIMARY KEY (id),
    UNIQUE KEY accounts_portfolio_id (portfolio_id, id),
    UNIQUE KEY accounts_portfolio_name (portfolio_id, name),
    CONSTRAINT accounts_portfolio FOREIGN KEY (portfolio_id) REFERENCES portfolios (id),
    CONSTRAINT accounts_asset_type CHECK (asset_type IN ('Stock', 'Crypto', 'Realestate', 'Pension', 'Funds', 'Saving')),
    CONSTRAINT accounts_active CHECK (active IN (FALSE, TRUE))
) ENGINE = InnoDB DEFAULT CHARACTER SET = utf8mb4;
