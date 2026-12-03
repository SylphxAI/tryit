/** @jsxImportSource solid-js */
import { X } from 'lucide-solid'
import { Show } from 'solid-js'
import { priceTaxNote } from '@/features/plus/lib/pricing-display'
import { SubscribeButton } from '@/features/plus/solid/subscribe-button'
import { formatPrice, type PlanCard } from '@/lib/billing/plus'
import type { Locale } from '@/lib/i18n/config'
import { createTranslator } from '@/lib/i18n/translate'
import { localizedPath } from '@/lib/seo/urls'
import { ARCHIVE_CHECKOUT_TRIGGER, archiveCheckoutPath } from '../lib/archive-checkout'
import { ARCHIVE_WINDOW_DAYS } from '../lib/archive-days'

export function ArchiveCheckout(props: {
	ref: (element: HTMLDialogElement) => void
	locale: Locale
	signedIn: boolean
	selectedDay: string
	pass: PlanCard | null
	games: number
}) {
	const t = createTranslator(props.locale)
	const callback = () => archiveCheckoutPath(props.locale, props.selectedDay)
	const plans = () =>
		localizedPath(
			props.locale,
			`/pricing?${new URLSearchParams({ callbackUrl: callback(), trigger: ARCHIVE_CHECKOUT_TRIGGER })}`,
		)
	return (
		<dialog
			ref={props.ref}
			aria-labelledby="archive-pass-title"
			aria-describedby="archive-pass-description"
			class="chrome-dialog max-sm:mb-0 max-sm:w-full max-sm:max-w-none max-sm:rounded-b-none max-sm:pb-[max(1.25rem,env(safe-area-inset-bottom))]"
		>
			<form method="dialog" class="absolute end-2 top-2">
				<button
					autofocus
					type="submit"
					class="chrome-control size-11 justify-center rounded-full"
					aria-label={t('consent.close')}
				>
					<X size={20} aria-hidden="true" />
				</button>
			</form>
			<p class="eyebrow">{t('archive.eyebrow')}</p>
			<Show
				when={props.pass}
				keyed
				fallback={
					<>
						<h2 id="archive-pass-title" class="mt-2 me-9 font-display text-2xl">
							{t('archive.passUnavailable')}
						</h2>
						<p id="archive-pass-description" class="mt-2 text-sm text-muted-foreground">
							{t('archive.passRetry')}
						</p>
					</>
				}
			>
				{(pass) => (
					<>
						<h2
							id="archive-pass-title"
							class="mt-2 me-9 font-display text-2xl font-bold leading-tight text-balance"
						>
							{t('archive.passTitle', { days: pass.accessDays })}
						</h2>
						<p
							id="archive-pass-description"
							class="mt-2 text-sm leading-relaxed text-muted-foreground"
						>
							{t('archive.passBenefit', { games: props.games, count: ARCHIVE_WINDOW_DAYS })}
						</p>
						<p
							class="mt-4 mb-4 rounded-xl bg-accent-warm-soft px-3 py-2 text-base font-semibold text-accent-warm-foreground tabular-nums"
							data-archive-pass-quote
						>
							{t('plus.passOffer.price', {
								price: formatPrice(pass.amountMinor, pass.currency, props.locale),
							})}
						</p>
						<SubscribeButton
							compact
							planId={pass.id}
							currency={pass.currency}
							amountMinor={pass.amountMinor}
							taxNote={priceTaxNote(pass)}
							locale={props.locale}
							signedIn={props.signedIn}
							subscribed={false}
							label={t('plus.pricing.continueToPayment')}
							callbackUrl={callback()}
							checkoutTrigger={ARCHIVE_CHECKOUT_TRIGGER}
						/>
					</>
				)}
			</Show>
			<a
				href={plans()}
				class="mt-2 flex min-h-11 items-center justify-center text-center text-sm text-muted-foreground underline underline-offset-4 hover:text-foreground"
			>
				{t('archive.compareMemberships')}
			</a>
		</dialog>
	)
}
