-- Permanent, non-player-keyed proof of a subscription token fully voided by Play.
CREATE TABLE IF NOT EXISTS store_voids (
  provider text NOT NULL,
  receipt_hash text NOT NULL,
  PRIMARY KEY (provider, receipt_hash)
);
