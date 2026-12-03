import { expect, test } from 'bun:test'
import { archiveCheckoutPath, selectArchiveDay } from './archive-checkout'

const days = ['2026-12-01', '2026-11-30', '2026-11-29']

test('checkout returns to the selected day at the same localized archive', () => {
	const day = selectArchiveDay(days, '2026-11-30')
	expect(archiveCheckoutPath('en-US', day)).toBe('/archive?date=2026-11-30')
	expect(archiveCheckoutPath('ja', day)).toBe('/ja/archive?date=2026-11-30')
})

test('archive ignores dates outside the currently published window and invalid input', () => {
	for (const day of [null, '2026-12-02', '2026-10-01', '2026-11-31', '//example.com']) {
		expect(selectArchiveDay(days, day)).toBe(days[0]!)
	}
})
