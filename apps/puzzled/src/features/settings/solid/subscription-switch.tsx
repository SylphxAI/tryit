/** @jsxImportSource solid-js */
import { ConnectError } from '@connectrpc/connect'
import { uuidv7 } from '@sylphx/sdk/runtime'
import { type Accessor, createSignal, For, Show } from 'solid-js'
import {
	PlanChangeTiming,
	type PreviewPlanChangeResponse,
} from '@/gen/connect/puzzled/v1/billing_pb'
import { minorUnitsToMajor } from '@/lib/billing/plus'
import { primary, secondary } from './subscription-buttons'
import type { SubscriptionActions, SubscriptionCopy, SubscriptionView } from './subscription-state'

export function SubscriptionSwitch(props: {
	current: Accessor<SubscriptionView>
	locale: string
	back: string
	t: SubscriptionCopy
	date: (ms: number | null) => string
	actions: SubscriptionActions
}) {
	const {
		current,
		t,
		date,
		actions: { busy, run },
	} = props
	const [quote, setQuote] = createSignal<{
		planId: string
		timing: PlanChangeTiming
		data: PreviewPlanChangeResponse
		id: string
	}>()
	const [undoId, setUndoId] = createSignal<string>()
	return (
		<div class="space-y-3">
			<Show when={current().scheduledPlanChange} keyed>
				{(scheduled) => (
					<div class="space-y-2 rounded-xl border border-border p-4">
						<p>
							{t('scheduledPlan', {
								plan: t(`plan.${scheduled.planId}`),
								date: date(scheduled.effectiveAtMs),
							})}
						</p>
						<button
							type="button"
							class={secondary}
							disabled={busy()}
							onClick={() =>
								run(async ({ undoPlan }) => {
									const id = undoId() ?? uuidv7()
									setUndoId(id)
									await undoPlan(id)
									setUndoId(undefined)
									return t('planChangeUndone')
								})
							}
						>
							{t('undoPlanChange')}
						</button>
					</div>
				)}
			</Show>
			<Show when={current().pendingPlanChange} keyed>
				{(pending) => (
					<div class="space-y-3 rounded-xl border border-border p-4">
						<p role="status">
							{t(
								pending.paymentState === 'failed'
									? 'planChangeFailed'
									: pending.recoveryUrl
										? 'planPaymentRequired'
										: 'planPaymentPending',
							)}
						</p>
						<div class="flex flex-wrap gap-2">
							<Show when={pending.recoveryUrl}>
								<a
									class={primary}
									href={pending.recoveryUrl}
									target="_blank"
									rel="noopener noreferrer"
								>
									{t('completePayment')}
								</a>
							</Show>
							<button
								type="button"
								class={secondary}
								disabled={busy()}
								onClick={() => run(async () => {})}
							>
								{t('checkPaymentStatus')}
							</button>
						</div>
					</div>
				)}
			</Show>
			<Show
				when={
					current().salesOpen &&
					current().changeablePlanIds.length > 0 &&
					!current().pendingPlanChange
				}
			>
				<Show
					when={quote()}
					keyed
					fallback={
						<div class="flex flex-wrap gap-2">
							<For each={current().changeablePlanIds}>
								{(planId) => {
									const plan = t(`plan.${planId}`)
									const preview = (timing: PlanChangeTiming) =>
										run(async ({ previewPlan }) => {
											const data = await previewPlan(planId, timing)
											setQuote({ planId, timing, data, id: uuidv7() })
										})
									return (
										<>
											<Show when={current().immediateUpgradePlanIds.includes(planId)}>
												<button
													type="button"
													class={secondary}
													disabled={busy()}
													onClick={() => preview(PlanChangeTiming.IMMEDIATE)}
												>
													{t('quoteUpgrade', { plan })}
												</button>
											</Show>
											<button
												type="button"
												class={secondary}
												disabled={busy()}
												onClick={() => preview(PlanChangeTiming.PERIOD_END)}
											>
												{t('quotePlanChange', { plan })}
											</button>
										</>
									)
								}}
							</For>
						</div>
					}
				>
					{({ planId, timing, data, id }) => {
						const immediate = timing === PlanChangeTiming.IMMEDIATE
						const price = new Intl.NumberFormat(props.locale, {
							style: 'currency',
							currency: data.currency,
						}).format(
							minorUnitsToMajor(
								Number(immediate ? data.amountDueNowMinor : data.chargeMinor),
								data.currency,
							),
						)
						return (
							<div class="space-y-3 rounded-xl border border-border p-4">
								<p>
									{t(immediate ? 'upgradeQuote' : 'planChangeQuote', {
										plan: t(`plan.${planId}`),
										date: date(Number(immediate ? data.nextRenewalAtMs : data.effectiveAtMs)),
										price,
									})}
								</p>
								<div class="flex flex-wrap gap-2">
									<button
										type="button"
										class={primary}
										disabled={busy()}
										onClick={() =>
											run(
												async ({ changePlan }) => {
													try {
														const result = await changePlan(planId, id, timing, data.quoteToken)
														setQuote(undefined)
														if (result.applied) return t('planChanged')
														if (!immediate) return t('planChangeScheduled')
													} catch (error) {
														// Discard the idempotency key only after a definitive quote refusal.
														if (
															error instanceof ConnectError &&
															error.rawMessage === 'plan_quote_changed'
														)
															setQuote(undefined)
														throw error
													}
												},
												{ readbackOnFailure: true },
											)
										}
									>
										{t(immediate ? 'confirmUpgrade' : 'schedulePlanChange')}
									</button>
									<button
										type="button"
										class={secondary}
										disabled={busy()}
										onClick={() => setQuote(undefined)}
									>
										{props.back}
									</button>
								</div>
							</div>
						)
					}}
				</Show>
			</Show>
		</div>
	)
}
