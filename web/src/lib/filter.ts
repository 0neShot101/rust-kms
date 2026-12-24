import type { Family, FamilyCounts } from '#lib/types/filter.ts';

/**
 * Tells whether an entry belongs to the selected family.
 * @param family - The selected family.
 * @param name - The application or group name of the entry.
 */
export const isInFamily = (family: Family, name: string): boolean => {
	if (family === 'all') {
		return true;
	}

	return name.toLowerCase().startsWith('office') === (family === 'office');
};

/**
 * Counts the entries in each family.
 * @param names - The application or group name of every entry.
 */
export const countFamilies = (names: string[]): FamilyCounts => {
	const office = names.filter((name) => isInFamily('office', name)).length;

	return { all: names.length, windows: names.length - office, office };
};

/**
 * Tells whether an entry contains every word of a search.
 * @param query - The search text.
 * @param texts - Everything the search looks at.
 */
export const matches = (query: string, texts: string[]): boolean => {
	const text = texts.join(' ').toLowerCase();

	return query
		.toLowerCase()
		.split(/\s+/)
		.every((word) => text.includes(word));
};
