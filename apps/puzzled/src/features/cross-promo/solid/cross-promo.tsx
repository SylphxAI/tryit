/** @jsxImportSource solid-js */
import { createSignal, For, onCleanup, onMount, Show } from 'solid-js'
import { trackSignalEvent } from '@/features/analytics/lib/consent'
import { CROSS_PROMO_PATH, type CrossPromoApp, fallbackApps } from '../lib/catalogue'

let pending: Promise<readonly CrossPromoApp[]> | undefined

function readCatalogue() {
	pending ??= fetch(CROSS_PROMO_PATH, {
		credentials: 'omit',
		redirect: 'error',
		signal: AbortSignal.timeout(2500),
	})
		.then(async (response) => {
			if (!response.ok) return fallbackApps
			const apps: unknown = await response.json()
			return Array.isArray(apps) ? apps : fallbackApps
		})
		.catch(() => fallbackApps)
		.finally(() => {
			pending = undefined
		})
	return pending
}

export function CrossPromo(props: { heading: string; placement: 'footer' | 'daily_result' }) {
	const [apps, setApps] = createSignal(fallbackApps)
	onMount(() => {
		let mounted = true
		onCleanup(() => {
			mounted = false
		})
		void readCatalogue().then((catalogue) => {
			if (mounted) setApps(catalogue)
		})
	})
	const inFooter = () => props.placement === 'footer'
	return (
		<Show when={apps().length > 0}>
			<div
				class={
					inFooter()
						? 'flex flex-wrap items-baseline gap-x-5 border-t border-hairline pt-2'
						: 'flex flex-wrap items-center justify-between gap-x-4 mt-4 rounded-lg border border-hairline px-3 text-sm text-muted-foreground'
				}
				data-cross-promo={props.placement}
			>
				<p class="text-sm font-medium">{props.heading}</p>
				<ul class="flex min-w-0 flex-wrap gap-x-4">
					<For each={inFooter() ? apps() : apps().slice(0, 1)}>
						{(app) => (
							<li class="min-w-0 max-w-full">
								<a
									class="inline-flex min-h-11 max-w-full items-center gap-1 break-anywhere text-foreground underline-offset-4 hover:underline"
									href={app.href}
									rel="noreferrer"
									onClick={() =>
										trackSignalEvent('cross_promo_click', {
											target_slug: app.slug,
											placement: props.placement,
										})
									}
								>
									<span>{app.name}</span>
									<span class="shrink-0" aria-hidden="true">
										↗
									</span>
								</a>
							</li>
						)}
					</For>
				</ul>
			</div>
		</Show>
	)
}
