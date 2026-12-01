CREATE TABLE "native_daily_starts" (
  "user_id" uuid NOT NULL,
  "day_key" date NOT NULL,
  "game_slug" text NOT NULL,
  "difficulty" text NOT NULL,
  "started_at" timestamptz NOT NULL DEFAULT clock_timestamp(),
  CONSTRAINT "native_daily_starts_pkey" PRIMARY KEY ("user_id", "day_key", "game_slug", "difficulty")
);

CREATE TABLE "store_purchases" (
  "provider" text NOT NULL,
  "receipt_hash" text NOT NULL,
  "user_id" uuid,
  "sku" text NOT NULL,
  "ownership" text NOT NULL,
  "starts_at" timestamptz NOT NULL,
  "expires_at" timestamptz NOT NULL,
  "observed_at" timestamptz NOT NULL,
  "revoked" boolean NOT NULL,
  "family_key" text,
  "detached" boolean NOT NULL DEFAULT false,
  CONSTRAINT "store_purchases_pkey" PRIMARY KEY ("provider", "receipt_hash")
);
CREATE INDEX "store_purchases_user_idx" ON "store_purchases" ("user_id", "expires_at") WHERE "user_id" IS NOT NULL;
CREATE INDEX "store_purchases_family_idx" ON "store_purchases" ("provider", "family_key") WHERE "family_key" IS NOT NULL;
