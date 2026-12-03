# Content Security Policy

SolidStart middleware gives each dynamic response a fresh nonce and configures
script, frame and connect directives. The nonce authorizes Solid hydration and
the inline theme bootstrap. Strict Dynamic permits those scripts to load the
chunks they need. The policy never permits inline scripts by default or uses
Unsafe Eval outside development. JSON-LD is inert data; board style attributes
are allowed independently of scripts.

Shared HTML instead uses SHA-256 for inline code and matching integrity
attributes for parser-loaded scripts and preloads. The final HTTP boundary
waits for the complete document and verifies its browser asset receipt before
removing the nonce. Failure preserves the original private, nonced response.
See [public page delivery](public-page-delivery.md) for admission, retention,
and CDN usage. Browser verification should observe security policy violations
from document start, not only after hydration.
