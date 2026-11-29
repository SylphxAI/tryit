/** @jsxImportSource solid-js */
import { type Accessor, createSignal, For, Show } from 'solid-js'
import type { PreviewPlanChangeResponse } from '@/gen/connect/puzzled/v1/billing_pb'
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
									const id = undoId() ?? crypto.randomUUID()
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
			<Show when={current().changeablePlanIds.length > 0}>
				<Show
					when={quote()}
					keyed
					fallback={
						<div class="flex flex-wrap gap-2">
							<For each={current().changeablePlanIds}>
								{(planId) => (
									<button
										type="button"
										class={secondary}
										disabled={busy()}
										onClick={() =>
											run(async ({ previewScheduledPlan }) => {
												const data = await previewScheduledPlan(planId)
												setQuote({ planId, data, id: crypto.randomUUID() })
											})
										}
									>
										{t('quotePlanChange', { plan: t(`plan.${planId}`) })}
									</button>
								)}
							</For>
						</div>
					}
				>
					{({ planId, data, id }) => (
						<div class="space-y-3 rounded-xl border border-border p-4">
							<p>
								{t('planChangeQuote', {
									plan: t(`plan.${planId}`),
									date: date(Number(data.effectiveAtMs)),
									price: new Intl.NumberFormat(props.locale, {
										style: 'currency',
										currency: data.currency,
									}).format(minorUnitsToMajor(Number(data.chargeMinor), data.currency)),
								})}
							</p>
							<div class="flex flex-wrap gap-2">
								<button
									type="button"
									class={primary}
									disabled={busy()}
									onClick={() =>
										run(async ({ schedulePlan }) => {
											await schedulePlan(planId, id)
											setQuote(undefined)
											return t('planChangeScheduled')
										})
									}
								>
									{t('schedulePlanChange')}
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
					)}
				</Show>
			</Show>
		</div>
	)
}
