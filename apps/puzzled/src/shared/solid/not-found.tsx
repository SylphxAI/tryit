/** @jsxImportSource solid-js */

import { useLocation } from '@solidjs/router'
import { HttpStatusCode } from '@solidjs/start'
import { PageMeta } from '@sylphx/solid-web/meta'
import { pageLocale } from '@/lib/i18n/page-locale'
import { createTranslator } from '@/lib/i18n/translate'
import { localizedPath } from '@/lib/seo/urls'

export default function NotFound() {
	const location = useLocation()
	const locale = () => pageLocale(location.pathname)
	const t = () => createTranslator(locale())
	return (
		<main class="page-shell-wide space-y-4 py-16">
			<HttpStatusCode code={404} />
			<PageMeta
				title={t()('common.notFound.title')}
				meta={[{ name: 'robots', content: 'noindex, nofollow' }]}
			/>
			<p class="text-sm font-semibold text-muted-foreground">{t()('common.notFound.eyebrow')}</p>
			<h1 class="font-display text-3xl">{t()('common.notFound.title')}</h1>
			<p>{t()('common.notFound.description')}</p>
			<a class="chrome-control border border-hairline" href={localizedPath(locale(), '/games')}>
				{t()('common.notFound.browseCta')}
			</a>
		</main>
	)
}
