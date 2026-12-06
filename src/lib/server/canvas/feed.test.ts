import { describe, expect, it } from 'vitest';
import { assignmentsFromIcs } from './feed.ts';

const ics = [
	'BEGIN:VCALENDAR',
	'BEGIN:VEVENT',
	'UID:event-assignment-override-616754',
	'DTSTART:20261205T055900Z',
	'SUMMARY:🔥 Lab Activity 6 [FA26 ECE 353 001]',
	'URL:https://canvas.wisc.edu/calendar?include_contexts=course_516350&month=12#assignment_3080261',
	'END:VEVENT',
	'BEGIN:VEVENT',
	'UID:event-assignment-42',
	'DTSTART;VALUE=DATE:20261210',
	'SUMMARY:A very long assignment title that the feed folds onto a',
	'  second line [MATH 431]',
	'END:VEVENT',
	'BEGIN:VEVENT',
	'UID:event-calendar-event-9',
	'DTSTART:20261203T150000Z',
	'SUMMARY:Office hours',
	'END:VEVENT',
	'END:VCALENDAR'
].join('\r\n');

describe('assignmentsFromIcs', () => {
	const items = assignmentsFromIcs(ics);

	it('keeps assignments and drops plain calendar events', () => {
		expect(items.map((i) => i.id)).toEqual(['event-assignment-3080261', 'event-assignment-42']);
	});

	it('splits course from title, cleans emoji, links to the assignment page', () => {
		expect(items[0]).toEqual({
			id: 'event-assignment-3080261',
			title: 'Lab Activity 6',
			course: 'ECE 353',
			dueAt: '2026-12-05T05:59:00Z',
			allDay: false,
			url: 'https://canvas.wisc.edu/courses/516350/assignments/3080261'
		});
	});

	it('unfolds long lines and reads all-day dates', () => {
		expect(items[1]).toMatchObject({
			title: 'A very long assignment title that the feed folds onto a second line',
			course: 'MATH 431',
			dueAt: '2026-12-10',
			allDay: true
		});
	});
});
