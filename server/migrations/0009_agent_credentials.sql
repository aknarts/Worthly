CREATE TABLE agent_credentials (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    portfolio_id BIGINT UNSIGNED NOT NULL,
    user_id BIGINT UNSIGNED NOT NULL,
    label VARCHAR(191) COLLATE utf8mb4_0900_bin NOT NULL,
    token_hash BINARY(32) NOT NULL,
    can_write BOOLEAN NOT NULL,
    expires_at DATETIME NOT NULL,
    revoked_at DATETIME,
    PRIMARY KEY (id),
    UNIQUE KEY agent_token_hash (token_hash),
    CONSTRAINT agent_membership FOREIGN KEY (portfolio_id, user_id)
        REFERENCES portfolio_memberships (portfolio_id, user_id) ON DELETE CASCADE,
    CONSTRAINT agent_can_write CHECK (can_write IN (FALSE, TRUE))
) ENGINE = InnoDB DEFAULT CHARACTER SET = utf8mb4;
