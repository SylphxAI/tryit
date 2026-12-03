import { createHash } from 'node:crypto'
import { type DefaultTreeAdapterTypes, parse } from 'parse5'

type AssetDigest = (path: string) => string | undefined
const integrity = (script: string) =>
	`sha256-${createHash('sha256').update(script).digest('base64')}`

/** Edit only actual HTML attributes, preserving Solid's document and hydration bytes. */
export function secureSharedDocument(html: string, nonce: string, assetDigest: AssetDigest) {
	const document = parse(html, { sourceCodeLocationInfo: true })
	const root = document.childNodes.find((node) => 'tagName' in node && node.tagName === 'html')
	if (!root || !('childNodes' in root) || !root.sourceCodeLocation?.endTag) return
	const body = root.childNodes.find(
		(node): node is DefaultTreeAdapterTypes.Element => 'tagName' in node && node.tagName === 'body',
	)
	if (!body?.sourceCodeLocation?.endTag) return

	const hashes = new Set<string>()
	const edits: { start: number; end: number; text: string }[] = []
	let entry = false
	let content = false
	function visit(node: DefaultTreeAdapterTypes.Node): boolean {
		if ('tagName' in node) {
			const attr = (name: string) => node.attrs.find((attribute) => attribute.name === name)?.value
			const location = node.sourceCodeLocation
			const nonceAttribute = location?.attrs?.nonce
			if (nonceAttribute) {
				if (attr('nonce') !== nonce) return false
				edits.push({ start: nonceAttribute.startOffset, end: nonceAttribute.endOffset, text: '' })
			}
			if (node.tagName === 'main') content = true
			const script = node.tagName === 'script' && attr('type') !== 'application/ld+json'
			const preload =
				node.tagName === 'link' &&
				(attr('rel') === 'modulepreload' || (attr('rel') === 'preload' && attr('as') === 'script'))
			if (node.tagName === 'link' && attr('rel') === 'stylesheet') {
				const href = attr('href')
				if (!href || !assetDigest(href)) return false
			}
			if (script || preload) {
				if (!nonceAttribute || !location?.startTag) return false
				const path = attr(script ? 'src' : 'href')
				if (path) {
					const digest = assetDigest(path)
					if (!digest || attr('integrity') !== undefined || attr('crossorigin') !== undefined)
						return false
					hashes.add(digest)
					const end = location.startTag.endOffset - 1
					const offset = html[end - 1] === '/' ? end - 1 : end
					edits.push({
						start: offset,
						end: offset,
						text: ` integrity="${digest}" crossorigin="anonymous"`,
					})
					if (script && attr('type') === 'module') entry = true
				} else if (script && location.endTag && attr('src') === undefined) {
					const scriptText = node.childNodes
						.map((child) => ('value' in child ? child.value : ''))
						.join('')
					hashes.add(integrity(scriptText))
				} else return false
			}
		}
		return !('childNodes' in node) || node.childNodes.every(visit)
	}
	if (!visit(root) || !entry || !content) return
	let result = html
	for (const { start, end, text } of edits.sort((a, b) => b.start - a.start)) {
		result = result.slice(0, start) + text + result.slice(end)
	}
	if (result.includes(nonce)) return
	return { html: result, sources: [...hashes].map((hash) => `'${hash}'`).join(' ') }
}
