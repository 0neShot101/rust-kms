import type { Client, Product } from '#lib/types/api.ts';

/** Props for the ClientTable component. */
export interface ClientTableProps {
	/** Machines to show, in order. */
	clients: Client[];
}

/** Props for the ProductTable component. */
export interface ProductTableProps {
	/** Products to show, in order. */
	products: Product[];
}
