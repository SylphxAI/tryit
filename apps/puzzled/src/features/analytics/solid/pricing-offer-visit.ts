import { createContext, onCleanup, useContext } from 'solid-js'
import type { PlanId } from '@/lib/billing/plus'
import { cookieConsent, onConsentChange } from '../lib/consent'
import { trackGa4PricingOffer } from '../lib/ga4-pricing-offer'
import { trackPricingOrPaywallView } from '../lib/signal-stages'

/** Provided by the route, above keyed pricing data, so query refreshes are not visits. */
export const PricingOfferVisit = createContext<Set<'plus' | 'family' | 'pass'>>()

export function usePricingOfferVisibility() {
	const viewed = useContext(PricingOfferVisit)
	return (row: HTMLElement, card: 'plus' | 'family' | 'pass', plan: PlanId) => {
		if (!viewed || viewed.has(card) || typeof IntersectionObserver !== 'function') return
		let unsubscribe = () => {}
		onCleanup(() => unsubscribe())
		const report = () => {
			if (viewed.has(card) || !cookieConsent().analytics) return
			viewed.add(card)
			trackGa4PricingOffer('plus_view', plan)
		}
		observeVisible(row, () => {
			const initial = cookieConsent()
			if (initial.ready) return report()
			if (initial.gpc || (!initial.explicit && !initial.unanswered)) return
			unsubscribe = onConsentChange(() => {
				unsubscribe()
				const current = cookieConsent()
				if (initial.explicit ? current.explicit : current.unanswered) report()
			})
		})
	}
}

/** Report once on real viewport exposure, not mount or hidden content. */
function observeVisible(row: HTMLElement, exposed: () => void) {
	if (typeof IntersectionObserver !== 'function') return
	const observer = new IntersectionObserver(
		([entry]) => {
			if (!entry || entry.intersectionRatio < 0.5 || document.hidden) return
			const { x, y, width, height } = entry.intersectionRect
			if (width <= 0 || height <= 0) return
			if (!row.contains(document.elementFromPoint(x + width / 2, y + height / 2))) return
			if (row.checkVisibility?.({ opacityProperty: true, visibilityProperty: true }) === false)
				return
			stop()
			exposed()
		},
		{ threshold: 0.5 },
	)
	const onVisible = () => {
		if (document.hidden) return
		observer.unobserve(row)
		observer.observe(row)
	}
	observer.observe(row)
	document.addEventListener('visibilitychange', onVisible)
	const stop = () => {
		observer.disconnect()
		document.removeEventListener('visibilitychange', onVisible)
	}
	onCleanup(stop)
}

export function observePricingOrPaywall(element: HTMLElement, surface: string) {
	let stop = () => {}
	onCleanup(() => stop())
	observeVisible(element, () => {
		const initial = cookieConsent()
		if (initial.gpc || (!initial.explicit && !initial.unanswered)) return
		if (initial.ready) {
			trackPricingOrPaywallView(surface)
			return
		}
		// Resolve policy for the choice at exposure, never a later opt-in.
		stop = onConsentChange(() => {
			stop()
			const current = cookieConsent()
			if (initial.explicit ? current.explicit : current.unanswered)
				trackPricingOrPaywallView(surface)
		})
	})
}
