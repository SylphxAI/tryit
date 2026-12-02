export type MarketingFaqItem = {
	question: string
	answer: string
}

export function faqSchema(items: readonly MarketingFaqItem[]) {
	return {
		'@type': 'FAQPage',
		mainEntity: items.map(({ question, answer }) => ({
			'@type': 'Question',
			name: question,
			acceptedAnswer: { '@type': 'Answer', text: answer },
		})),
	}
}
