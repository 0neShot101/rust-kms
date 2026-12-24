import { fetchClients } from '#lib/api.ts';

import type { PageLoad } from './$types';

/** Loads the client ledger, again whenever `app:clients` is invalidated. */
export const load: PageLoad = async ({ fetch, depends }) => {
	depends('app:clients');

	return { clients: await fetchClients(fetch) };
};
