import { error } from '@sveltejs/kit';

import type { Client, Product } from '#lib/types/api.ts';

const hasFields = (value: unknown, texts: string[], number: string): boolean => {
	if (typeof value !== 'object' || value === null) {
		return false;
	}

	const fields = new Map<string, unknown>(Object.entries(value));

	return (
		texts.every((name) => typeof fields.get(name) === 'string') &&
		typeof fields.get(number) === 'number'
	);
};

const isClient = (value: unknown): value is Client =>
	hasFields(
		value,
		['id', 'machine', 'application', 'product', 'status', 'address', 'lastSeen', 'epid'],
		'requests'
	);

const isProduct = (value: unknown): value is Product =>
	hasFields(value, ['name', 'group', 'key'], 'protocol');

const fetchList = async <T>(
	fetcher: typeof fetch,
	path: string,
	isItem: (value: unknown) => value is T
): Promise<T[]> => {
	const response = await fetcher(path);
	if (response.ok === false) {
		return error(response.status, await response.text());
	}

	const body: unknown = await response.json();
	if (Array.isArray(body) === false || body.every(isItem) === false) {
		return error(500, 'The server sent an answer this page does not understand.');
	}

	return body;
};

/**
 * Loads every recorded client, most recent first.
 * @param fetcher - The `fetch` of the load event.
 */
export const fetchClients = (fetcher: typeof fetch): Promise<Client[]> =>
	fetchList(fetcher, '/api/clients', isClient);

/**
 * Loads every product the server knows.
 * @param fetcher - The `fetch` of the load event.
 */
export const fetchProducts = (fetcher: typeof fetch): Promise<Product[]> =>
	fetchList(fetcher, '/api/products', isProduct);
