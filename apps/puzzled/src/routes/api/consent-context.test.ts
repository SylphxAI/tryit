import { expect, test } from 'bun:test'
import { GET } from './consent-context'

test.each([
	['US', 'ROW', true],
	['BR', 'ROW', false],
	['XX', 'EEA', false],
	['GB', 'EEA', false],
])(
	'returns policy decisions without exposing the region code %s',
	async (country, region, optOutMarket) => {
		const response = GET({
			request: new Request('https://tryit.fun/api/consent-context', {
				headers: { 'CF-IPCountry': country },
			}),
		})
		const body = await response.json()
		expect(response.headers.get('Cache-Control')).toBe('private, no-store')
		expect(
			Object.keys(body)
				.filter((key) => key !== 'stream')
				.sort(),
		).toEqual(['gpc', 'ids', 'mayIdentify', 'optOutMarket', 'region'])
		expect(body).toMatchObject({ region, optOutMarket, mayIdentify: false })
	},
)

test('returns validated Ads configuration on the private consent endpoint', async () => {
	const config = {
		GA_MEASUREMENT_ID: 'G-J5P11P794N',
		GOOGLE_ADS_ID: 'AW-18596053831',
		GOOGLE_ADS_PURCHASE_LABEL: 'didiCKiywr8dEMeGpaNF',
	}
	const before = [...Object.keys(config), 'META_PIXEL_ID'].map(
		(key) => [key, process.env[key]] as const,
	)
	Object.assign(process.env, config)
	try {
		const request = new Request('https://tryit.fun/api/consent-context', {
			headers: { 'CF-IPCountry': 'DE', 'Sec-GPC': '1' },
		})
		const response = GET({ request })
		expect(response.headers.get('cache-control')).toBe('private, no-store')
		expect(await response.json()).toMatchObject({
			region: 'EEA',
			gpc: true,
			ids: {
				ga: config.GA_MEASUREMENT_ID,
				ads: config.GOOGLE_ADS_ID,
				adsPurchaseLabel: config.GOOGLE_ADS_PURCHASE_LABEL,
			},
		})
		delete process.env.GOOGLE_ADS_ID
		expect((await GET({ request }).json()).ids).toEqual({
			ga: config.GA_MEASUREMENT_ID,
			ads: null,
			adsPurchaseLabel: null,
			meta: null,
		})
		process.env.META_PIXEL_ID = '1234567890'
		expect((await GET({ request }).json()).ids.meta).toBe('1234567890')
	} finally {
		for (const [key, value] of before) {
			if (value === undefined) delete process.env[key]
			else process.env[key] = value
		}
	}
})

for (const verification of [
	{ 'x-puzzled-verification': '1' },
	{ 'user-agent': 'puzzled-verify-live/1 fixture' },
]) {
	test('verification requests do not receive a browser Signal stream', async () => {
		const previous = process.env.SYLPHX_PUBLISHABLE_KEY
		process.env.SYLPHX_PUBLISHABLE_KEY = 'sylphx_pk_local_fixture'
		try {
			const read = (headers: HeadersInit) =>
				GET({ request: new Request('https://tryit.test/api/consent-context', { headers }) }).json()
			expect((await read({})).stream).toBeDefined()
			const headers = new Headers()
			for (const [name, value] of Object.entries(verification)) if (value) headers.set(name, value)
			expect((await read(headers)).stream).toBeUndefined()
		} finally {
			if (previous === undefined) delete process.env.SYLPHX_PUBLISHABLE_KEY
			else process.env.SYLPHX_PUBLISHABLE_KEY = previous
		}
	})
}

test('migrates first-touch attribution without granting fresh retention, and respects GPC', () => {
	const call = (cookie: string, extra?: Record<string, string>) =>
		GET({
			request: new Request('https://tryit.fun/api/consent-context', {
				headers: { 'sec-fetch-site': 'same-origin', cookie, ...extra },
			}),
		}).headers.getSetCookie()
	const previous = 'puzzled_signup_attr=s%3Dshare; puzzled_attr=obsolete'
	const cookies = call(previous)
	expect(cookies).toContain('tryit_signup_attr=s%3Dshare; Path=/; SameSite=Lax; Secure')
	expect(
		cookies.filter((cookie) => /puzzled_(?:signup_)?attr=; Max-Age=0/.test(cookie)),
	).toHaveLength(2)
	expect(
		call(previous + '; tryit_signup_attr=s%3Dother').some((cookie) =>
			cookie.startsWith('tryit_signup_attr='),
		),
	).toBe(false)
	const gpc = call(previous + '; tryit_signup_attr=s%3Dother', { 'sec-gpc': '1' })
	expect(gpc.find((cookie) => cookie.startsWith('tryit_signup_attr='))).toContain('Max-Age=0')
	expect(call(previous, { 'sec-fetch-site': 'cross-site' })).toEqual([])
})
