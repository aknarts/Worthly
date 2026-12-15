CREATE TABLE exchange_rates (
    snapshot_id BIGINT UNSIGNED NOT NULL,
    from_currency CHAR(3) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    to_currency CHAR(3) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
    rate_date DATE NOT NULL,
    rate DECIMAL(57, 28) NOT NULL,
    PRIMARY KEY (snapshot_id, from_currency, to_currency),
    CONSTRAINT rates_snapshot FOREIGN KEY (snapshot_id) REFERENCES snapshots (id) ON DELETE CASCADE,
    CONSTRAINT rates_currencies CHECK (
        from_currency IN ('CZK', 'EUR', 'USD') AND to_currency IN ('CZK', 'EUR', 'USD')
        AND from_currency <> to_currency
    ),
    CONSTRAINT rates_positive CHECK (rate > 0)
) ENGINE = InnoDB DEFAULT CHARACTER SET = utf8mb4;
