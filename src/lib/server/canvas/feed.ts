// Canvas calendar feed (Canvas → Calendar → "Calendar Feed"), URL in CANVAS_FEED_URL.
// Wired into the board as a source in ../sources/canvas.ts.
// The URL itself is the credential (anyone with it can read your calendar), so
// treat it like an API key: .env only, never commit it.
//
// Ported from portfolio-2's src/data/canvas.ts, minus the Astro/zod wrapper.
import type { FeedItem } from '../merge.ts';

type Prop = { params: string; value: string };

/** Minimal iCalendar (RFC 5545) reader: enough for Canvas feeds, no dependency. */
export function parseIcs(ics: string): Record<string, Prop>[] {
	// Long lines are "folded": CRLF + one space/tab continues the previous line.
	const lines = ics.replace(/\r?\n[ \t]/g, '').split(/\r?\n/);
	const events: Record<string, Prop>[] = [];
	let current: Record<string, Prop> | null = null;

	for (const line of lines) {
		if (line === 'BEGIN:VEVENT') current = {};
		else if (line === 'END:VEVENT') {
			if (current) events.push(current);
			current = null;
		} else if (current) {
			// NAME;PARAM=x;PARAM=y:value  (value may itself contain ':')
			const colon = line.indexOf(':');
			if (colon < 0) continue;
			const [name = '', ...params] = line.slice(0, colon).split(';');
			const value = line
				.slice(colon + 1)
				.replace(/\\n/gi, '\n')
				.replace(/\\([,;\\])/g, '$1');
			current[name.toUpperCase()] = { params: params.join(';'), value };
		}
	}
	return events;
}

/** DTSTART → { dueAt, allDay }. Canvas emits UTC instants or bare dates. */
function parseDate({ params, value }: Prop) {
	if (/VALUE=DATE(?!-)/.test(params) || /^\d{8}$/.test(value)) {
		return { dueAt: `${value.slice(0, 4)}-${value.slice(4, 6)}-${value.slice(6, 8)}`, allDay: true };
	}
	const m = value.match(/^(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})Z$/);
	// Floating / TZID times would need a timezone table; fail loudly rather than guess.
	if (!m) throw new Error(`unsupported DTSTART: ${params} ${value}`);
	const [, y, mo, d, h, mi, s] = m;
	return { dueAt: `${y}-${mo}-${d}T${h}:${mi}:${s}Z`, allDay: false };
}

/**
 * "A2 [FA26 ECE 353 001]" → { title: "A2", course: "ECE 353" }
 * Term and section are optional ("[FA26 ECE 203]"); plain calendar events have no brackets.
 */
function splitSummary(summary: string) {
	const m = summary.match(/^(.*?)\s*\[(?:[A-Z]{2}\d{2}\s+)?([A-Z][A-Z ]*\d{3}[A-Z]?)(?:\s+\d{3})?\]$/);
	return m ? { title: cleanTitle(m[1] ?? ''), course: m[2] ?? null } : { title: cleanTitle(summary), course: null };
}

/** "🔥 Lab Activity 6  " → "Lab Activity 6". Drops emoji (incl. variation selectors / ZWJ sequences). */
function cleanTitle(title: string) {
	return title
		.replace(/[\p{Extended_Pictographic}\u{1F1E6}-\u{1F1FF}\u{1F3FB}-\u{1F3FF}\u{FE0F}\u{200D}\u{20E3}]/gu, '')
		.replace(/\s+/g, ' ')
		.trim();
}

/**
 * The feed links to the calendar view:
 *   https://canvas.wisc.edu/calendar?include_contexts=course_516350&...#assignment_3080261
 * For assignments, link straight to the assignment page instead:
 *   https://canvas.wisc.edu/courses/516350/assignments/3080261
 */
function linkOf(raw: string | undefined): string | null {
	if (!raw) return null;
	try {
		const u = new URL(raw);
		const course = u.searchParams.get('include_contexts')?.match(/^course_(\d+)$/)?.[1];
		const assignment = u.hash.match(/^#assignment_(\d+)$/)?.[1];
		return course && assignment ? `${u.origin}/courses/${course}/assignments/${assignment}` : raw;
	} catch {
		return null;
	}
}

/**
 * Stable id, matching portfolio-2's planner ids.
 * Section-specific due dates come through as "event-assignment-override-616754";
 * the URL's #assignment_3112938 still names the real assignment, so prefer that.
 */
function idOf(uid: string, rawUrl: string | undefined): string {
	const assignment = rawUrl?.match(/#assignment_(\d+)$/)?.[1];
	return uid.startsWith('event-assignment-') && assignment ? `event-assignment-${assignment}` : uid;
}

/** Assignments only: plain calendar events (lectures, office hours) aren't tasks. */
export function assignmentsFromIcs(ics: string): FeedItem[] {
	return parseIcs(ics)
		.filter((e) => e.UID && e.DTSTART && e.SUMMARY && e.UID.value.startsWith('event-assignment-'))
		.map((e) => ({
			id: idOf(e.UID!.value, e.URL?.value),
			...splitSummary(e.SUMMARY!.value),
			...parseDate(e.DTSTART!),
			url: linkOf(e.URL?.value)
		}));
}

export async function fetchFeed(url: string): Promise<FeedItem[]> {
	const res = await fetch(url, { signal: AbortSignal.timeout(15_000) });
	if (!res.ok) throw new Error(`Canvas feed HTTP ${res.status}`);
	return assignmentsFromIcs(await res.text());
}
