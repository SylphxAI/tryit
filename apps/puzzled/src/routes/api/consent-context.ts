import { resolveEffectiveConsent } from '@sylphx/sdk/signal'
import { googleTagIds } from '@/features/analytics/lib/google-tag'
import { metaPixelId } from '@/features/analytics/lib/meta-pixel'
import { env } from '@/lib/env'
import { readSessionToken } from '@/lib/identity/session-cookie'
import { takeSignalSignUp } from '@/lib/identity/signal-sign-up'
import { migrateSignupAttribution } from '@/lib/identity/signup-attribution-cookie'
import { signalStreamConfig } from '@/lib/signal-config'

// Tryit adds South Korea, European territories, and regional aliases to the SDK's opt-in set.
const STRICT_TERRITORIES = new Set(
	'AC AN AX CP DG EA EU EZ GF GG GI GP IC IM JE KR MF MQ RE SJ SU TA UK UN XK YT YU'.split(' '),
)

// The ten supported opt-out markets are a narrower policy than the existing
// broad ROW/EEA bucket, which remains unchanged.
const OPT_OUT_MARKETS = new Set('US CA AU NZ JP HK TW SG AE IL'.split(' '))

// Only policy decisions leave the server. Page HTML and cache keys stay geo-neutral.
export function GET({ request }: { request: Request }) {
	const country = request.headers.get('CF-IPCountry') ?? ''
	const candidate = /^[A-Z]{2}$/.test(country) && !STRICT_TERRITORIES.has(country) ? country : 'EEA'
	const { analytics_storage } = resolveEffectiveConsent({ region: candidate })
	const headers = new Headers({ 'cache-control': 'private, no-store' })
	const signal = request.headers.get('Sec-GPC')
	const gpc = signal !== null && signal !== '0'
	migrateSignupAttribution(request, headers, gpc)
	const signup = takeSignalSignUp(request, headers)
	// Match the API's verification-traffic exclusion; a publishable key cannot attest QA.
	const verification =
		request.headers.has('x-puzzled-verification') ||
		request.headers.get('user-agent')?.startsWith('puzzled-verify-live/')
	return Response.json(
		{
			region: analytics_storage === 'granted' ? 'ROW' : 'EEA',
			optOutMarket: OPT_OUT_MARKETS.has(country),
			gpc,
			mayIdentify:
				!gpc &&
				!verification &&
				request.headers.get('sec-fetch-site') === 'same-origin' &&
				Boolean(readSessionToken(request)),
			signup: gpc || verification ? undefined : signup,
			ids: { ...googleTagIds(env), meta: metaPixelId(env) },
			stream: verification ? undefined : signalStreamConfig(),
		},
		{ headers },
	)
}
