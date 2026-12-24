/** Product family a list can be narrowed to. */
export type Family = 'all' | 'windows' | 'office';

/** Number of entries in each family. */
export type FamilyCounts = Record<Family, number>;

/** Props for the FilterBar component. */
export interface FilterBarProps {
	/** Text to search for. */
	query: string;
	/** Selected family. */
	family: Family;
	/** Entries in each family that match the search. */
	counts: FamilyCounts;
	/** Label and placeholder of the search field. */
	label: string;
}
