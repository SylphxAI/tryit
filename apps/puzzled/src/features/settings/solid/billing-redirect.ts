import { defaultLocale } from '@/lib/i18n/config'
import { localeFromPathname } from '@/lib/i18n/page-locale'
import { localizedPath } from '@/lib/seo/urls'
import { subscriptionPath } from './subscription-return'

/**
 * Permanently redirect `/account/billing` deep links (and supported localized
 * variants) to TryIt's canonical subscription settings route while preserving
 * query parameters and leaving unknown subpaths untouched (404).
 */
export function accountBillingRedirect(request: Request): Response | undefined {
	if (request.method !== 'GET' && request.method !== 'HEAD') return
	const { pathname, search } = new URL(request.url)
	const locale = localeFromPathname(pathname)
	const route = locale ? pathname.slice(locale.length + 1) : pathname
	if (route !== '/account/billing' && route !== '/account/billing/') return
	const target = localizedPath(locale ?? defaultLocale, subscriptionPath)
	return new Response(null, {
		status: 308,
		headers: {
			Location: `${target}${search}`,
			'Cache-Control': 'private, no-store',
		},
	})
}
