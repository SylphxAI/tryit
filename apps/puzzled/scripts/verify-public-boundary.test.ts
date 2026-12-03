import { expect, test } from 'bun:test'
import { findPublicLeaks } from './verify-public-boundary'

test('blocks old public branding, infra, provider, and tenant identifiers', () => {
	expect(
		findPublicLeaks(
			'/assets/post-signup.js',
			'CloudFlare Sylphx Events Sylphx Signal puzzled_dismissed_notices org_fs01xyz prj_fs01abc env_fs01xyz gpt-6.2 OpenAI Backblaze Hetzner',
		),
	).toEqual([
		'cloudflare',
		'sylphx events',
		'sylphx signal',
		'puzzled_dismissed_notices',
		'org_fs01xyz',
		'prj_fs01abc',
		'env_fs01xyz',
		'gpt-6.2',
		'openai',
		'backblaze',
		'hetzner',
	])
})

test('permits an active RPC only in assets, not copy, and rejects lookalikes', () => {
	const rpc = '/puzzled.v1.FunnelService/RecordEvent'
	expect(findPublicLeaks('/_build/assets/funnel.js', rpc)).toEqual([])
	expect(findPublicLeaks('/privacy', rpc)).toEqual(['puzzled.v1.funnelservice/recordevent'])
	expect(
		findPublicLeaks('/_build/assets/funnel.js', 'puzzled_new_cookie puzzleDate puzzleData'),
	).toEqual(['puzzled_new_cookie'])
	expect(
		findPublicLeaks('/privacy', 'tryit_dismissed_notices Meta Pixel Google Analytics'),
	).toEqual([])
})
