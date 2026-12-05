import { describe, expect, test } from 'bun:test'
import { resolve } from 'node:path'
import { scanRepo, scanSource } from './check-observability-guards'

const root = resolve(import.meta.dir, '..')

describe('observability & Zero-Knowledge static guards', () => {
	test('clean repository passes all static guards with zero violations', () => {
		expect(scanRepo(root)).toEqual([])
	})

	test('catches unauthenticated Server-Timing injection and verification_timing usage', () => {
		expect(
			scanSource(
				'crates/puzzled-server/src/bootstrap/router.rs',
				'response.headers_mut().insert("server-timing", val);',
			).map((v) => v.rule),
		).toEqual(['no-unauth-server-timing'])

		expect(
			scanSource(
				'crates/puzzled-server/src/bootstrap/router.rs',
				'.layer(axum::middleware::from_fn(crate::shared::verification_timing::observe))',
			).map((v) => v.rule),
		).toEqual(['no-unauth-server-timing'])

		// Removing Server-Timing defensively is permitted.
		expect(
			scanSource(
				'crates/puzzled-capabilities/src/shared/wide_event.rs',
				'response.headers_mut().remove("server-timing");',
			),
		).toEqual([])
	})

	test('catches empty catch {} blocks in web production code', () => {
		expect(
			scanSource('apps/puzzled/src/lib/example.ts', 'try { run() } catch {}').map((v) => v.rule),
		).toEqual(['no-empty-catch'])
		expect(
			scanSource('apps/puzzled/src/lib/example.ts', 'try { run() } catch (e) {   \n }').map(
				(v) => v.rule,
			),
		).toEqual(['no-empty-catch'])
		expect(
			scanSource(
				'apps/puzzled/src/lib/example.ts',
				'try { run() } catch (error) { logger.warn("failed", { error }) }',
			),
		).toEqual([])
	})

	test('catches §8.1 browser Purchase and Google Ads conversion postbacks', () => {
		for (const sample of [
			`fbq('track', 'Purchase', { value: 9.99, currency: 'USD' })`,
			`gtag('event', 'conversion', { send_to: 'AW-123/abc', value: 9.99 })`,
			`gtag('event', 'purchase', { value: 9.99 })`,
			`trackMetaPurchase(receipt)`,
			`trackCheckoutPurchase(receipt)`,
		]) {
			expect(
				scanSource('apps/puzzled/src/features/analytics/lib/sample.ts', sample).map((v) => v.rule),
				sample,
			).toEqual(['no-browser-revenue-postback'])
		}
		expect(
			scanSource(
				'apps/puzzled/src/features/analytics/lib/sample.ts',
				`fbq('track', 'PageView'); gtag('event', 'page_view', {});`,
			),
		).toEqual([])
	})

	test('catches silent Money .ok() swallows in billing and money adapters', () => {
		expect(
			scanSource(
				'crates/puzzled-server/src/bootstrap/connect_billing/subscription.rs',
				'let catalog = money.catalog().await.ok();',
			).map((v) => v.rule),
		).toEqual(['no-silent-money-swallow'])
		expect(
			scanSource(
				'crates/puzzled-server/src/bootstrap/connect_billing/subscription.rs',
				'let sub = money.subscription_detail(&owned.id, subject).await.ok();',
			).map((v) => v.rule),
		).toEqual(['no-silent-money-swallow'])
		expect(
			scanSource(
				'crates/puzzled-capabilities/src/money/client.rs',
				'let catalog = self.catalog().await.ok();',
			).map((v) => v.rule),
		).toEqual(['no-silent-money-swallow'])
	})
})
