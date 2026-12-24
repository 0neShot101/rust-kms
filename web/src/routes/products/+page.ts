import { fetchProducts } from '#lib/api.ts';

import type { PageLoad } from './$types';

/** Loads the product list. */
export const load: PageLoad = async ({ fetch }) => ({ products: await fetchProducts(fetch) });
