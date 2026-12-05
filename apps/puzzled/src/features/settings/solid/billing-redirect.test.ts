import { describe, expect, test } from 'bun:test'
import { accountBillingRedirect } from './billing-redirect'

const origin = 'http://web.example.internal'

describe('account billing redirect', () => {
	test.each([
		['GET', '/account/billing', '/settings/subscription'],
		['HEAD', '/account/billing', '/settings/subscription'],
		['GET', '/account/billing/', '/settings/subscription'],
		['HEAD', '/account/billing/', '/settings/subscription'],
		['GET', '/account/billing?from=email', '/settings/subscription?from=email'],
		['HEAD', '/account/billing?from=email', '/settings/subscription?from=email'],
		['GET', '/account/billing/?from=email', '/settings/subscription?from=email'],
	])('permanently redirects %s %s to %s with 308', (method, path, expected) => {
		const response = accountBillingRedirect(new Request(origin + path, { method }))
		expect(response?.status).toBe(308)
		expect(response?.headers.get('location')).toBe(expected)
		expect(response?.headers.get('cache-control')).toBe('private, no-store')
		expect(response?.body).toBeNull()
	})

	test.each([
		['/en-US', '/settings/subscription'],
		['/en-us', '/settings/subscription'],
		['/en-GB', '/en-GB/settings/subscription'],
		['/zh-HK', '/zh-HK/settings/subscription'],
		['/zh-hk', '/zh-HK/settings/subscription'],
		['/zh-TW', '/zh-TW/settings/subscription'],
		['/zh-CN', '/zh-CN/settings/subscription'],
		['/ja', '/ja/settings/subscription'],
		['/es', '/es/settings/subscription'],
		['/pt-BR', '/pt-BR/settings/subscription'],
		['/pt-br', '/pt-BR/settings/subscription'],
	])('canonicalizes localized %s/account/billing to %s in one 308 hop', (prefix, expected) => {
		const query = '?from=email&utm_source=receipt'
		for (const method of ['GET', 'HEAD']) {
			for (const suffix of ['/account/billing', '/account/billing/']) {
				const response = accountBillingRedirect(
					new Request(`${origin}${prefix}${suffix}${query}`, { method }),
				)
				expect(response?.status).toBe(308)
				expect(response?.headers.get('location')).toBe(`${expected}${query}`)
				expect(response?.headers.get('cache-control')).toBe('private, no-store')
			}
		}
	})

	test('preserves encoded query verbatim without trusting host headers or locale cookies', () => {
		const query = '?from=email&utm_source=a%20b&utm_source=support&next=%2F%2Fexample.invalid'
		const response = accountBillingRedirect(
			new Request(`${origin}/account/billing${query}`, {
				headers: { cookie: 'NEXT_LOCALE=es', 'x-forwarded-host': 'example.invalid' },
			}),
		)
		expect(response?.status).toBe(308)
		expect(response?.headers.get('location')).toBe(`/settings/subscription${query}`)
	})

	test.each([
		'/account',
		'/account/billing/unknown',
		'/account/billing/invoices',
		'/ja/account/billing/unknown',
		'/en-US/account/billing/unknown',
		'/account/billing//',
		'/account/billing-extra',
		'/de/account/billing',
		'/en/account/billing',
		'/api/account/billing',
		'//example.invalid/account/billing',
		'/en-US//account/billing',
		'/account/%2Fbilling',
		'/settings/subscription',
	])('leaves %s untouched so unknown paths return 404', (path) => {
		for (const method of ['GET', 'HEAD']) {
			expect(accountBillingRedirect(new Request(origin + path, { method }))).toBeUndefined()
		}
	})

	test.each(['POST', 'PUT', 'PATCH', 'DELETE'])(
		'leaves non-read %s requests untouched',
		(method) => {
			expect(
				accountBillingRedirect(new Request(`${origin}/account/billing?from=email`, { method })),
			).toBeUndefined()
		},
	)
})
