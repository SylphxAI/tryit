/** @jsxImportSource solid-js */

import { Check, Play } from 'lucide-solid'
import { createEffect, createSignal, For, Show } from 'solid-js'
import {
	observePricingOrPaywall,
	usePricingOfferVisibility,
} from '@/features/analytics/solid/pricing-offer-visit'
import { ARCHIVE_WINDOW_DAYS } from '@/features/daily/lib/archive-days'
import { CHANGELOG_PATH } from '@/features/marketing/changelog-path'
import { MarketingFaq } from '@/features/marketing/solid/marketing-faq'
import { MarketingHero } from '@/features/marketing/solid/marketing-hero'
import { MarketingSection } from '@/features/marketing/solid/marketing-section'
import { formatPrice, type PlanCard } from '@/lib/billing/plus'
import { gamePath } from '@/lib/game-slug'
import { createTranslator } from '@/lib/i18n/translate'
import { localizedPath } from '@/lib/seo/urls'
import { cn } from '@/lib/utils'
import { JsonLd } from '@/shared/solid/json-ld'
import { PageMeta } from '@/shared/solid/page-meta'
import { SiteShell } from '@/shared/solid/site-shell'
import { priceTaxNote } from '../lib/pricing-display'
import { CurrencySwitcher } from './currency-switcher'
import { PlusOffer } from './plus-offer'
import styles from './pricing.module.css'
import type { PricingData } from './pricing-data'
import { SubscribeButton } from './subscribe-button'

export function PricingPage(props: { data: PricingData }) {
	return (
		<SiteShell data={props.data.shell} signedIn={props.data.signedIn}>
			<PageMeta value={props.data.meta} />
			{props.data.productJsonLd && <JsonLd value={props.data.productJsonLd} />}
			<PricingBody data={props.data} />
		</SiteShell>
	)
}

function PricingBody({ data }: { data: PricingData }) {
	const {
		locale,
		cards,
		gameCount,
		practiceCount,
		freeSlug,
		freeName,
		currencies,
		currency,
		familyMax,
		plusMember,
		signedIn,
		checkout,
		plan,
		currencySwitch,
		callbackUrl,
		plusCheckoutTrigger,
		familyCheckoutTrigger,
	} = data
	const translate = createTranslator(locale)
	const t = (key: string, values?: Record<string, string | number>) =>
		translate(`plus.pricing.${key}`, { days: ARCHIVE_WINDOW_DAYS, ...values })
	const tPlus = (key: string) => translate(`plus.${key}`)
	const href = (path: string) => localizedPath(locale, path)
	const freeExitHref = href(data.fromDailyUnlock ? '/games' : gamePath(freeSlug))
	const backToToday = tPlus('unlock.backToToday')
	const monthly = (family: boolean) =>
		cards.find((card) => card.family === family && card.interval === 'month')
	const yearly = (family: boolean) =>
		cards.find((card) => card.family === family && card.interval === 'year')
	const practiceBenefit = t('includesPractice', { practiceCount })
	const everydayBenefits = [t('includesAdFree'), t('includesSync')]
	const includes = (family: boolean) => [
		t('includesAllGames', { count: gameCount }),
		practiceBenefit,
		t('includesArchive'),
		t('includesStats'),
		...(family ? [t('includesFamily', { count: familyMax })] : []),
	]

	const observeOffer = usePricingOfferVisibility()
	let passPriceRow!: HTMLParagraphElement
	createEffect(() => {
		if (passPriceRow && plusOnce && !plusMember) {
			observePricingOrPaywall(passPriceRow, plusCheckoutTrigger)
			observeOffer(passPriceRow, 'pass', plusOnce.id)
		}
	})
	const plusOnce = cards.find((card) => !card.family && card.interval === 'once')
	const plusYear = yearly(false)
	const plusMonth = monthly(false)
	const familyYear = yearly(true)
	const familyMonth = monthly(true)
	const initial = (family: boolean, fallback: PlanCard | undefined) => {
		const carried = family ? currencySwitch?.family : currencySwitch?.plus
		if (carried == null)
			return (
				cards.find(
					(card) => card.family === family && card.interval !== 'once' && card.id === plan,
				) ?? fallback
			)
		if (currencySwitch?.currency !== currency) return undefined
		return cards.find(
			(card) =>
				card.family === family &&
				card.interval !== 'once' &&
				card.id === carried &&
				card.currency === currencySwitch.currency,
		)
	}
	const initialPlus = plusMember ? undefined : initial(false, plusYear ?? plusMonth)
	const initialFamily = initial(true, familyYear ?? familyMonth)
	let plusChoice = initialPlus
	let familyChoice = initialFamily
	const [plusUnavailable, setPlusUnavailable] = createSignal(
		Boolean(!plusMember && currencySwitch?.plus && !initialPlus),
	)
	const [familyUnavailable, setFamilyUnavailable] = createSignal(
		Boolean(currencySwitch?.family && !initialFamily),
	)
	const rememberSelections = (nextCurrency: string, focused: boolean) => {
		// Carry only plan identities, never prices, consent, or checkout state.
		const url = new URL(window.location.href)
		url.searchParams.set('quoteCurrency', nextCurrency)
		url.searchParams.set('plusPlan', plusChoice?.id ?? '')
		url.searchParams.set('familyPlan', familyChoice?.id ?? '')
		window.history.replaceState({ ...window.history.state, pricingCurrencyFocus: focused }, '', url)
	}
	const restoreCurrencyFocus = () => {
		if (!currencySwitch || !window.history.state?.pricingCurrencyFocus) return false
		const { pricingCurrencyFocus: _, ...state } = window.history.state
		window.history.replaceState(state, '')
		return true
	}
	const memberButtonClass = [
		'pressable inline-flex min-h-12 w-full items-center justify-center gap-2 rounded-full',
		'bg-primary px-5 font-semibold text-primary-foreground transition-colors hover:bg-primary-hover',
		'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring',
	].join(' ')
	const textLinkClass = [
		'inline-flex min-h-11 items-center justify-center text-[15px] font-semibold',
		'underline underline-offset-4 hover:text-foreground',
	].join(' ')

	const craftProof = (
		<MarketingSection id="tryit-craft" class="pt-0 md:pt-0">
			<div class="border-t border-hairline pt-3 text-sm text-muted-foreground">
				<p class="flex flex-wrap items-baseline gap-x-1.5">
					<span class="font-semibold text-foreground">{t('craft.active')}</span>
					<span aria-hidden="true">·</span>
					<a
						href={href(CHANGELOG_PATH)}
						class="inline-flex min-h-11 items-center gap-1 underline underline-offset-4 hover:text-foreground"
					>
						{t('craft.link')} <span aria-hidden="true">→</span>
					</a>
				</p>
				<ul class="grid list-disc gap-x-8 gap-y-2 pl-5 md:grid-cols-3">
					<li>{translate('footer.tagline')}</li>
					<For each={['verified', 'sharing']}>{(key) => <li>{t(`craft.${key}`)}</li>}</For>
				</ul>
			</div>
		</MarketingSection>
	)
	const buyerFaq = <MarketingFaq id="buyer-faq" {...data.buyerFaq} class={styles.faq} />
	const everydayBenefitList = (
		<ul class="mt-3 flex flex-wrap gap-x-5 gap-y-1 px-1 text-sm text-muted-foreground">
			<For each={plusMember ? [practiceBenefit, ...everydayBenefits] : everydayBenefits}>
				{(line) => (
					<li class="flex items-start gap-2">
						<Check class="mt-0.5 h-4 w-4 shrink-0 text-success" aria-hidden="true" />
						{line}
					</li>
				)}
			</For>
		</ul>
	)

	if (data.planState !== 'open') {
		const closed = data.planState === 'closed'
		return (
			<main
				id="main-content"
				tabIndex={-1}
				data-pricing-page=""
				class={cn('flex-1', styles.page, styles.closed)}
			>
				<MarketingHero
					eyebrow={tPlus('name')}
					title={t('title')}
					lead={t('lead', { count: gameCount })}
					actions={
						<a
							href={freeExitHref}
							class="pressable inline-flex h-12 items-center gap-2 rounded-full border border-border bg-card px-5 font-semibold transition-colors hover:bg-muted"
						>
							<Play class="h-4 w-4" aria-hidden="true" />
							{data.fromDailyUnlock
								? backToToday
								: t('playFree', { game: freeName, count: gameCount })}
						</a>
					}
				/>
				<MarketingSection id="plans" flush>
					<div class="surface-card max-w-xl p-6 sm:p-7">
						<p class="flex items-center gap-2 text-sm font-semibold">
							<span
								class="inline-block h-2.5 w-2.5 rounded-[3px] bg-accent-warm"
								aria-hidden="true"
							/>
							{tPlus('name')}
						</p>
						<h2 class="mt-2 font-display text-2xl">
							{t(closed ? 'closedTitle' : 'unavailableTitle')}
						</h2>
						<p class="mt-2 text-[15px] text-muted-foreground">
							{t(closed ? 'closedBody' : 'unavailableBody')}
						</p>
						{closed ? (
							<p class="mt-1 text-[15px] font-semibold">{t('purchasesSoon')}</p>
						) : (
							<button class={textLinkClass} type="button" onClick={() => window.location.reload()}>
								{t('retryPlans')}
							</button>
						)}
						<ul class="mt-5 space-y-2.5 border-t border-border pt-5">
							<For each={[...includes(true), ...everydayBenefits]}>
								{(line) => (
									<li class="flex items-start gap-2.5 text-[15px]">
										<Check class="mt-0.5 h-4 w-4 shrink-0 text-success" aria-hidden="true" />
										{line}
									</li>
								)}
							</For>
						</ul>
					</div>
				</MarketingSection>
				{craftProof}
				{buyerFaq}
			</main>
		)
	}

	const planLinks = (
		<div class={styles.planLinks}>
			{familyYear || familyMonth ? (
				<a href="#family" class={cn(styles.planLink, styles.familyJump)}>
					{t('familyLink', { count: familyMax })}
				</a>
			) : null}
			<a href={freeExitHref} class={styles.planLink}>
				{data.fromDailyUnlock ? backToToday : t('notNowPlayFree', { count: gameCount })}
			</a>
		</div>
	)

	return (
		<main id="main-content" tabIndex={-1} data-pricing-page="" class={cn('flex-1', styles.page)}>
			<section class={cn('page-shell-wide pb-8 pt-4 md:pb-10 md:pt-6 lg:pt-5', styles.shell)}>
				{checkout === 'cancelled' ? (
					<output class="mb-3 block rounded-xl bg-muted px-4 py-3 text-sm">
						{t('checkoutCancelled')}
					</output>
				) : null}
				<div class={styles.intro}>
					<div class={styles.currencyRow}>
						<CurrencySwitcher
							locale={locale}
							currencies={currencies}
							current={currency}
							beforeReload={rememberSelections}
							restoreFocus={restoreCurrencyFocus}
						/>
						{locale === 'ja' ? (
							<a
								href={href('/tokushoho')}
								class="inline-flex min-h-11 items-center text-xs underline underline-offset-2"
							>
								特定商取引法に基づく表記
							</a>
						) : null}
					</div>
					<h1
						class={cn(
							styles.title,
							'mt-1 font-display text-2xl leading-tight text-balance',
							'lg:mt-1.5 lg:text-4xl',
						)}
					>
						{t('title')}
					</h1>
				</div>
				<Show when={plusUnavailable() || familyUnavailable()}>
					<output class="mb-3 block rounded-xl bg-muted px-4 py-3 text-sm">
						{t('currencyPlanUnavailable')}
					</output>
				</Show>
				<div class={styles.tray}>
					{plusMember ? (
						<div id="plus" class={cn('scroll-mt-24', styles.offer)}>
							<div class={cn('surface-card p-5', styles.card, styles.featured)}>
								<p class="font-display text-xl">{t('currentPlan')}</p>
								<a href={href('/settings/subscription')} class={cn(memberButtonClass, 'mt-4')}>
									{t('manage')}
								</a>
							</div>
							{planLinks}
							{everydayBenefitList}
						</div>
					) : (
						<PlusOffer
							id="plus"
							title={tPlus('name')}
							subtitle={t('individualBody')}
							accentDot
							emphasized
							pricingPage
							features={includes(false)}
							radioName="plus-interval"
							returnAnchor="plus"
							initialPlan={initialPlus?.id ?? null}
							onPlanChange={(card) => {
								plusChoice = card
								setPlusUnavailable(false)
							}}
							callbackUrl={callbackUrl}
							checkoutTrigger={plusCheckoutTrigger}
							yearly={plusYear}
							monthly={plusMonth}
							locale={locale}
							signedIn={signedIn}
							subscribed={false}
							afterCheckout={planLinks}
							footerSlot={everydayBenefitList}
						/>
					)}
					{familyYear || familyMonth ? (
						<PlusOffer
							id="family"
							title={t('family')}
							pricingPage
							subtitle={t('familyBody', { count: familyMax })}
							features={includes(true)}
							radioName="family-interval"
							returnAnchor="family"
							initialPlan={initialFamily?.id ?? null}
							onPlanChange={(card) => {
								familyChoice = card
								setFamilyUnavailable(false)
							}}
							callbackUrl={callbackUrl}
							checkoutTrigger={familyCheckoutTrigger}
							yearly={familyYear}
							monthly={familyMonth}
							locale={locale}
							signedIn={signedIn}
							subscribed={plusMember}
						/>
					) : null}
				</div>
			</section>

			<MarketingSection id="plans" class="pt-0 md:pt-0">
				<div
					class={cn(
						styles.free,
						'flex flex-col justify-between gap-4 rounded-2xl border border-border p-5',
						'sm:flex-row sm:items-center sm:p-6',
					)}
				>
					<div>
						<h2 class="font-display text-xl">{t('freeTitle')}</h2>
						<p class="mt-1 text-sm text-muted-foreground">{t('freeBody')}</p>
					</div>
					<p class="shrink-0 font-display text-3xl tnum">{formatPrice(0, currency, locale)}</p>
				</div>
				<Show when={!plusMember && plusOnce ? plusOnce : undefined} keyed>
					{(pass) => (
						<section
							id="pass"
							aria-labelledby="pass-title"
							data-checkout-surface=""
							class="mt-4 grid min-w-0 scroll-mt-24 gap-4 rounded-2xl border border-border bg-card p-5 sm:grid-cols-2 sm:items-center sm:p-6"
						>
							<div>
								<h2 id="pass-title" class="font-display text-xl">
									{t('weekendPass', { days: pass.accessDays })}
								</h2>
								<p ref={passPriceRow} class="mt-1 font-display text-3xl tnum">
									{formatPrice(pass.amountMinor, pass.currency, locale)}
								</p>
								<p class="mt-1 text-sm text-muted-foreground">
									{t('passTerms', { days: pass.accessDays })}
								</p>
							</div>
							<SubscribeButton
								pricingPage
								planId={pass.id}
								amountMinor={pass.amountMinor}
								currency={pass.currency}
								taxNote={priceTaxNote(pass)}
								locale={locale}
								signedIn={signedIn}
								subscribed={false}
								label={t('continueToPayment')}
								callbackUrl={callbackUrl}
								checkoutTrigger={plusCheckoutTrigger}
							/>
						</section>
					)}
				</Show>
				<a
					href={href('/terms#subscriptions')}
					class="inline-flex min-h-11 items-center gap-1.5 text-sm font-semibold text-foreground hover:text-accent-warm-foreground"
				>
					{t('manage')}
					<span aria-hidden="true">→</span>
				</a>
			</MarketingSection>
			{craftProof}
			{buyerFaq}
		</main>
	)
}
