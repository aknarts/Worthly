CREATE TABLE trading212_connections (
    portfolio_id BIGINT UNSIGNED NOT NULL,
    account_id BIGINT UNSIGNED NOT NULL,
    demo BOOLEAN NOT NULL,
    credentials VARBINARY(8192) NOT NULL,
    PRIMARY KEY (portfolio_id, account_id, demo),
    CONSTRAINT trading212_connections_account FOREIGN KEY (portfolio_id, account_id)
        REFERENCES tracked_accounts (portfolio_id, id) ON DELETE CASCADE,
    CONSTRAINT trading212_connections_demo CHECK (demo IN (FALSE, TRUE))
) ENGINE = InnoDB;
