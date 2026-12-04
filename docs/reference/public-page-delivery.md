# Public page delivery

TryIt shares complete anonymous GET documents for Home, the game catalogue,
passive puzzle landings, the comparison index, and editorial guides. Locale
is part of the URL. Shared Home uses locale-only discovery prices and no
viewer state. Archive, pricing, priced comparisons and checkout remain private:
their offers can depend on the visitor's market or preference.
Account, auth, API writes and query-selected play are never shared.

## Edge rule

On the exact HTTPS host, make the eligible paths, hashed Vite assets and
sitemaps cache-eligible. Require GET, no query, and no Cookie, Authorization,
Proxy-Authorization, Range, X-Server-Id or X-Server-Instance. Bypass everything
else **before cache lookup**; Cloudflare does not key on arbitrary Vary fields.
Use the full URL and honor origin Cache-Control for edge and browser TTL.
Do not override no-store, cache responses without an explicit public policy,
serve stale on error, or rewrite/minify HTML scripts at the edge. Enable only
after the production origin returns public headers and a hash policy on the
same served SHA. When rolling back to a build without retained asset serving,
bypass shared documents first. Verify both repeat-hit and credentialed controls.

## Origin and releases

Only a complete 200 HTML response without Set-Cookie can be admitted. Hosting
terminates TLS and supplies the public HTTPS authority; the Nitro listener
URL is not the public URL. Use the same ingress-managed authority contract as
OAuth. The origin replaces the request nonce with exact inline-script hashes
and byte-verified script integrity. Cache life is at most 300 seconds and ends before
the product-day reset at midnight Asia/Hong_Kong. Home also expires before
its announcement snapshot becomes stale or a displayed notice ends. Fallback
Home documents remain private. No stale serving.

The production image publishes only hashed browser assets using its build-only
secret, through the canonical Sylphx API. Admission requires a successful
anonymous byte readback receipt. Nitro serves current assets locally; a prior
hashed URL can fall through to the same immutable bytes from TryIt's retained
bucket. Unsuccessful or ineligible asset responses are never immutable.
