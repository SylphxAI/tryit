#!/usr/bin/env bun
/**
 * Permanent HQ #682 CI static guards (`org:standards/rd-ops-interfaces-telemetry-money-and-sre-paper` §8.1 & §9):
 * 1. Zero unauthenticated `Server-Timing` / `verification_timing` exposure in production code.
 * 2. Zero empty `catch {}` blocks in web production code and zero silent Money `.ok()` swallows in Rust billing/money code.
 * 3. Zero direct browser revenue postbacks (`fbq('track', 'Purchase', ...)`, `gtag('event', 'conversion', ...)`, `trackMetaPurchase`, `trackCheckoutPurchase`, `adsPurchase`).
 */
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join, relative, resolve } from 'node:path'

export type Violation = {
	rule: string
	file: string
	line: number
	snippet: string
}

const SKIP_DIRS = new Set(['node_modules', 'target', '.output', '.vinxi', 'dist', '.git'])

function isTestFile(relPath: string): boolean {
	return (
		/(?:^|\/)(?:__tests__|e2e-tests|tests)\//.test(relPath) ||
		/\.(?:test|spec)\.[cm]?[jt]sx?$/.test(relPath) ||
		/(?:^|\/)(?:.*_tests|tests|test_support)\.rs$/.test(relPath) ||
		/_tests\//.test(relPath)
	)
}

function stripRustTestModule(content: string): string {
	// Stop scanning at the first `#[cfg(test)]` module block so inline unit tests
	// can exercise negative assertions (e.g. injecting a fake Server-Timing header to prove it is stripped).
	const match = /^\s*#\[cfg\(test\)\]/m.exec(content)
	return match ? content.slice(0, match.index) : content
}

function lineNumberAt(content: string, index: number): number {
	let line = 1
	for (let i = 0; i < index; i += 1) {
		if (content.charCodeAt(i) === 10) line += 1
	}
	return line
}

function lineSnippet(content: string, line: number): string {
	return (content.split('\n')[line - 1] ?? '').trim().slice(0, 140)
}

type RuleSpec = {
	rule: string
	pattern: RegExp
	applies: (relPath: string) => boolean
	preprocess?: (content: string, relPath: string) => string
}

const RULES: readonly RuleSpec[] = [
	{
		rule: 'no-unauth-server-timing',
		// Ban setting/inserting Server-Timing headers or referencing the deleted verification_timing module.
		pattern:
			/(?:\.(?:insert|append|set)\s*\(\s*['"]server-timing['"]|\bverification_timing\b|['"]server-timing['"]\s*:)/gi,
		applies: (rel) =>
			(rel.startsWith('crates/') && rel.endsWith('.rs')) ||
			(rel.startsWith('apps/puzzled/src/') && /\.[cm]?[jt]sx?$/.test(rel)),
		preprocess: (content, rel) => (rel.endsWith('.rs') ? stripRustTestModule(content) : content),
	},
	{
		rule: 'no-empty-catch',
		pattern: /\bcatch\s*(?:\([^)]*\))?\s*\{\s*\}/g,
		applies: (rel) => rel.startsWith('apps/puzzled/src/') && /\.[cm]?[jt]sx?$/.test(rel),
	},
	{
		rule: 'no-browser-revenue-postback',
		pattern:
			/(?:fbq\s*\(\s*['"]track(?:Custom)?['"]\s*,\s*['"]Purchase['"]|gtag\s*\(\s*['"]event['"]\s*,\s*['"](?:conversion|purchase)['"]|\b(?:trackMetaPurchase|trackCheckoutPurchase|adsPurchase)\b)/g,
		applies: (rel) => rel.startsWith('apps/puzzled/src/') && /\.[cm]?[jt]sx?$/.test(rel),
	},
	{
		rule: 'no-silent-money-swallow',
		// Ban `.ok()` / `.is_ok()` immediately swallowing Money/subscription/catalog async calls in billing/money paths.
		pattern:
			/\b(?:money|observed_money|self)\.(?:catalog|subscription_detail|checkout_session|try_check|subscriptions)\s*\([\s\S]{0,160}?\.await\s*\.(?:ok|is_ok)\(\)/g,
		applies: (rel) =>
			(rel.startsWith('crates/puzzled-server/src/bootstrap/connect_billing/') ||
				rel.startsWith('crates/puzzled-server/src/capabilities/money/')) &&
			rel.endsWith('.rs'),
		preprocess: (content) => stripRustTestModule(content),
	},
]

export function scanSource(relPath: string, content: string): Violation[] {
	if (isTestFile(relPath)) return []
	const violations: Violation[] = []
	for (const spec of RULES) {
		if (!spec.applies(relPath)) continue
		const text = spec.preprocess ? spec.preprocess(content, relPath) : content
		spec.pattern.lastIndex = 0
		for (let match = spec.pattern.exec(text); match !== null; match = spec.pattern.exec(text)) {
			const line = lineNumberAt(text, match.index)
			violations.push({
				rule: spec.rule,
				file: relPath,
				line,
				snippet: lineSnippet(text, line),
			})
		}
	}
	return violations
}

function walkFiles(root: string, dir: string, out: string[]) {
	for (const entry of readdirSync(dir)) {
		if (SKIP_DIRS.has(entry)) continue
		const full = join(dir, entry)
		const stat = statSync(full)
		if (stat.isDirectory()) walkFiles(root, full, out)
		else if (stat.isFile()) out.push(relative(root, full).replace(/\\/g, '/'))
	}
}

export function scanRepo(root: string): Violation[] {
	const files: string[] = []
	for (const top of ['crates', 'apps/puzzled/src']) {
		const full = join(root, top)
		try {
			if (statSync(full).isDirectory()) walkFiles(root, full, files)
		} catch {
			// Skip absent directories in synthetic fixtures.
		}
	}
	const violations: Violation[] = []
	for (const relPath of files.sort()) {
		violations.push(...scanSource(relPath, readFileSync(join(root, relPath), 'utf8')))
	}
	return violations
}

if (import.meta.main) {
	const root = resolve(import.meta.dir, '..')
	const violations = scanRepo(root)
	if (violations.length > 0) {
		console.error(
			`Observability & Zero-Knowledge guard failed (${violations.length} violation(s)):`,
		)
		for (const v of violations) {
			console.error(`  [${v.rule}] ${v.file}:${v.line}: ${v.snippet}`)
		}
		process.exit(1)
	}
	console.log('Observability & Zero-Knowledge static guards OK (0 violations)')
}
