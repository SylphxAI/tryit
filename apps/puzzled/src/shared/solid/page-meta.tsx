/** @jsxImportSource solid-js */
import {
	type PageMetaDescriptor,
	type PageMetaLink,
	PageMeta as SharedPageMeta,
} from '@sylphx/solid-web/meta'
import { For } from 'solid-js'
import type { PageMetadata } from '@/lib/seo/page-metadata'
import { JsonLd } from './json-ld'
import { siteSchemaNodes } from './site-schema'

export function PageMeta(props: { value: PageMetadata; schemaNodes?: readonly object[] }) {
	const value = () => props.value
	const metadata = (): PageMetaDescriptor[] => {
		const { description, robots, openGraph: og, twitter } = value()
		const image = og.images[0]
		return [
			{ name: 'description', content: description },
			...(robots ? [{ name: 'robots', content: 'noindex, nofollow' }] : []),
			{ property: 'og:type', content: og.type },
			{ property: 'og:site_name', content: og.siteName },
			{ property: 'og:url', content: og.url },
			{ property: 'og:locale', content: og.locale },
			...(og.alternateLocale ?? []).map((locale) => ({
				property: 'og:locale:alternate',
				content: locale,
			})),
			{ property: 'og:title', content: og.title },
			{ property: 'og:description', content: og.description },
			{ property: 'og:image', content: image.url },
			{ property: 'og:image:width', content: String(image.width) },
			{ property: 'og:image:height', content: String(image.height) },
			{ property: 'og:image:alt', content: image.alt },
			{ name: 'twitter:card', content: twitter.card },
			{ name: 'twitter:title', content: og.title },
			{ name: 'twitter:description', content: og.description },
			{ name: 'twitter:image', content: image.url },
		]
	}
	const links = (): PageMetaLink[] => {
		const { canonical, languages } = value().alternates
		return [
			{ rel: 'canonical', href: canonical },
			...Object.entries(languages ?? {}).map(([hreflang, href]) => ({
				rel: 'alternate',
				href,
				hreflang,
			})),
		]
	}
	const structuredData = () => {
		const site = siteSchemaNodes(new URL(value().alternates.canonical).origin)
		const context = { '@context': 'https://schema.org' }
		return props.schemaNodes
			? [{ ...context, '@graph': [...site, ...props.schemaNodes] }]
			: site.map((node) => ({ ...context, ...node }))
	}
	return (
		<>
			<For each={structuredData()}>{(schema) => <JsonLd value={schema} />}</For>
			<SharedPageMeta title={value().documentTitle} meta={metadata()} links={links()} />
		</>
	)
}
